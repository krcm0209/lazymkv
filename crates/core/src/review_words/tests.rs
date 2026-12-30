//! Tests of the words: that none is missing, that none names the inside of the program, and that the page the owner
//! read is what the code says.

use std::path::PathBuf;

use serde_json::json;

use super::page::{self, movie, picked, point, show, sound, video as title, MOVIE};
use super::*;
use crate::lang::language_name;
use crate::refusal::RefusalCode;
use crate::review::ReviewReason;
use crate::review_facts::{Became, DocTrack, Fact};
use crate::review_flow::{By, Does, Missing};
use crate::tracks::subtitle::SubtitleDrop;
use crate::tracks::SubtitleRole;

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
fn said_on(doc: ReviewDoc) -> Vec<String> {
    let flow = Flow::new(doc);
    match flow.questions().first() {
        Some(question) => says(&flow, question),
        None => notes(&flow),
    }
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
}

/// Over all sheets that the tests of the flow make with the engine's own rules: whatever is asked of a user has words.
#[test]
fn the_engine_s_own_sheets_are_put_into_plain_words() {
    for (name, doc) in crate::review_flow::tests::documents() {
        let flow = Flow::new(doc);
        for question in flow.questions() {
            assert_plain(&asks(&flow, &question), name);
            says(&flow, &question).iter().for_each(|said| assert_sentence(said, name));
            for field in &question.fields {
                for each in &field.choices {
                    let said = choice(&flow, field, each);
                    assert_plain(&said.head, name);
                    said.more.iter().for_each(|more| assert_sentence(more, name));
                }
            }
        }
        notes(&flow).iter().for_each(|said| assert_sentence(said, name));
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

/// A person reads the questions one after the other. The same sentence can stand at two videos, since each question
/// about tracks or a file is about its own one. A question that is not open is not shown before the last page.
#[test]
fn no_sheet_says_a_sentence_twice_and_no_open_question_is_silent() {
    for (name, flow) in every_sheet() {
        let mut before: Vec<String> = Vec::new();
        for question in flow.questions() {
            let said = says(&flow, &question);
            let mut own: Vec<&String> = said.iter().collect();
            own.sort();
            own.dedup();
            assert_eq!(own.len(), said.len(), "{name}, {:?}: {said:?}", question.id);
            // The sign says what a question about a file is asked for.
            let is_said_by_the_sign = matches!(question.id, QuestionId::Collision(_));
            if question.open && !question.facts.is_empty() && !is_said_by_the_sign {
                assert!(!said.is_empty(), "{name}: nothing is said at {:?} of {:?}", question.id, question.facts);
            }
            let is_of_its_video =
                matches!(question.id, QuestionId::Sound(_) | QuestionId::Subtitles(_) | QuestionId::Collision(_));
            if !is_of_its_video {
                let again = said.iter().find(|each| before.contains(each));
                assert_eq!(again, None, "{name}, {:?}", question.id);
            }
            before.extend(said.into_iter().filter(|_| question.open));
        }
        let last = notes(&flow);
        assert_eq!(last.iter().find(|each| before.contains(each)), None, "{name}, the last page");
    }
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
        both_with(&json!([])).iter().for_each(|doc| look_for(format!("{code:?}"), &refusal(doc, *code).unwrap()));
    }
    page::causes().iter().for_each(|cause| look_for(format!("{cause:?}"), &not_changeable(cause)));
    for (name, doc) in crate::review_flow::tests::documents() {
        let flow = Flow::new(doc);
        for question in flow.questions() {
            look_for(name.to_string(), &asks(&flow, &question));
            says(&flow, &question).iter().for_each(|said| look_for(name.to_string(), said));
            for field in &question.fields {
                // A movie or show of the list has its own name.
                for each in field.choices.iter().filter(|each| each.does != Does::ThisOne) {
                    let said = choice(&flow, field, each);
                    look_for(name.to_string(), &said.head);
                    said.more.iter().for_each(|more| look_for(name.to_string(), more));
                }
            }
        }
        notes(&flow).iter().for_each(|said| look_for(name.to_string(), said));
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
    assert_eq!(notes(&Flow::new(doc.clone())), [general]);
    doc.held = crate::review_doc::HeldAs::Filed;
    assert_eq!(notes(&Flow::new(doc)), [""; 0]);
    let asked = Flow::new(page::three_episodes(json!(["tv_unmapped"])));
    assert_eq!(notes(&asked), [""; 0]);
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
        let flow = Flow::new(doc);
        let questions = flow.questions();
        assert_eq!(questions[0].id, QuestionId::Identity);
        [says(&flow, &questions[0]), says(&flow, &questions[1])]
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
    let said: Vec<Vec<String>> = flow.questions().iter().map(|question| says(&flow, question)).collect();
    assert_eq!(said, [vec![first.to_string(), LIST.to_string()], vec![first.to_string()]]);
    assert_eq!(said_on(page::with_sound(vec![own()], json!(["commentary_detected"]))), [first]);
}

// ---- Sentences that were not true ----

/// A movie that is picked for a disc planned as a show has no episodes.
#[test]
fn a_movie_s_sheet_does_not_speak_of_episodes() {
    let doc = crate::review_tv::tests::a_movie_picked_for_a_show(false);
    let flow = Flow::new(doc);
    let questions = flow.questions();
    let titles = questions.iter().find(|question| question.id == QuestionId::Titles).unwrap();
    let said = says(&flow, titles);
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
        (SubtitleDrop::ExtraForced, "The disc has another track for the parts in another language."),
        (SubtitleDrop::ExtraDialogueTrack, "The disc has another track that says the same."),
        // Also an English track, when no subtitles are wanted.
        (SubtitleDrop::OtherLanguage, "You do not keep subtitles in this language."),
        (SubtitleDrop::Partial, "It has far fewer lines than another track."),
        (
            SubtitleDrop::DerivedForcedOnlyUnused,
            "It has only the lines for the parts in another language, taken from another track.",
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
    assert_eq!(on(&["alignment"]), [unclear]);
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
}

/// lazymkv puts nothing there while it does not know the folder.
#[test]
fn a_file_that_is_gone_is_tried_again_once_the_folder_is_known() {
    let gone = json!(["path_collision", {"what": "nothing_there", "title": page::key(1)}]);
    let mut collision = point("collision", Some(1), &[], gone);
    collision["answerable"] = json!(false);
    let sheet = |points: serde_json::Value| {
        page::read(movie(points, json!([title(1, 6360, "feature", json!([]))])))
    };
    let known = Flow::new(sheet(json!([collision])));
    let again = "The file that was in the way is gone. lazymkv tries again to put the movie there.";
    assert_eq!(notes(&known), [again]);
    let folder = point("folder", None, &["folder"], json!(["folder_found", {"what": "folders_found", "count": 1}]));
    let mut asked = sheet(json!([folder, collision]));
    asked.folder = serde_json::from_value(json!({"found": [{"name": MOVIE}], "new": "Kettles"})).unwrap();
    assert_eq!(notes(&Flow::new(asked)), ["The file that was in the way is gone."]);
    let mut show = page::three_episodes(json!([]));
    show.points.push(page::read(movie(json!([collision]), json!([]))).points.remove(0));
    let again = "The file that was in the way is gone. lazymkv tries again to put the video there.";
    assert_eq!(notes(&Flow::new(show)), [again]);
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
