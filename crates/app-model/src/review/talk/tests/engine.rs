//! What the engine does by itself, what it refuses, and a connection that is lost.

use lazymkv_core::job::State;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::PointKind;

use super::*;

/// The document of a disc on which one more question has come up.
fn with_a_new_question() -> ReviewDoc {
    let mut doc = document("everything");
    doc.points.push(document("damaged").points.pop().unwrap());
    doc
}

/// The first two questions of `everything` are answered.
fn answered_two() -> Desk {
    let mut desk = Desk::opens("everything");
    desk.choose(FOLDER_ID, "new");
    desk.next();
    desk.choose(&row(1), "feature");
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Sound(key(1))));
    desk
}

fn changes(job: &mut JobSummary) {
    job.review_reasons.push(ReviewReason::ReadErrors);
}

fn goes_on(job: &mut JobSummary) {
    job.state = State::Decided { approved: None };
}

fn is_waiting_line(desk: &Desk) -> bool {
    desk.page().buttons.iter().any(|button| button.waits)
}

#[test]
fn the_page_does_not_move_while_somebody_types() {
    let mut desk = Desk::opens("versions");
    desk.choose(&row(2), "cut");
    desk.types(&row(2), "Ext");
    let before = desk.page();
    assert_eq!(desk.told(changes), []);
    desk.wait(10);
    assert_eq!((desk.page(), desk.kinds()), (before.clone(), vec!["review"]));
    // The next press asks, and the text is still there.
    desk.choose(&row(3), "not_wanted");
    assert_eq!(desk.kinds(), ["review", "review"]);
    assert_eq!(desk.last().request, Request::Review { job: JOB.into(), all: false, with: ReviewWith::default() });
    desk.comes(&document("versions"));
    assert_eq!(desk.group(&row(2)).text.unwrap().text, "Ext");
    assert_eq!((desk.step(), desk.notice()), (at_question(QuestionId::Titles), None));

    // A text in the search is one too, until it was searched for.
    let mut desk = Desk::opens("unknown");
    desk.types(SEARCH, "Kettles");
    desk.told(changes);
    assert_eq!(desk.kinds(), ["review"]);
    desk.press(Press::Search);
    assert_eq!(desk.kinds(), ["review", "identity_search", "review"]);

    // Somebody types while the document is on its way: the question stays where it is, and the new one comes later.
    let mut desk = answered_two();
    desk.press(Press::Back);
    desk.told(changes);
    assert_eq!(desk.kinds(), ["review", "review"]);
    desk.choose(&row(2), "cut");
    desk.types(&row(2), "Ext");
    let mut doc = with_a_new_question();
    doc.points.rotate_right(1);
    desk.comes(&doc);
    assert_eq!(desk.step(), at_question(QuestionId::Titles));
    assert!(desk.notice().unwrap().starts_with("Something changed on this disc."));
    assert_eq!(desk.group(&row(2)).text.unwrap().text, "Ext");
}

#[test]
fn a_changed_disc_keeps_what_fits() {
    // Nothing on the document is another one: nobody is told of anything.
    let mut desk = answered_two();
    let before = desk.page();
    desk.told(changes);
    assert_eq!(desk.kinds(), ["review", "review"]);
    assert!(is_waiting_line(&desk));
    let mut doc = a_moment_later(&document("everything"));
    desk.comes(&doc);
    assert_eq!(desk.page(), before);

    // Something is, and it asks nothing.
    desk.told(|job| job.title = Some("Kettles".to_string()));
    doc.titles[0].seconds = Some(7_921);
    desk.comes(&doc);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. Your answers still fit."));
    assert_eq!(desk.step(), at_question(QuestionId::Sound(key(1))));
    assert_eq!(desk.given(FOLDER_ID), Some(("new", By::User)));
    // The next press takes the sentence away.
    desk.press(Press::Back);
    assert_eq!(desk.notice(), None);

    // Another file is in the way now. That question is new, though it had an answer, and the page opens it.
    let mut desk = answered_two();
    desk.to_the_end(&[(&file(1), "keep_both"), (DAMAGE_ID, "use")]);
    desk.press(Press::Later);
    desk.told(changes);
    assert_eq!(desk.kinds(), ["review"], "the page is hidden");
    desk.open(&document("everything"));
    assert_eq!(desk.kinds(), ["review", "review"]);
    let mut doc = document("everything");
    doc.titles[0].items.iter_mut().find(|item| item.id == file(1)).unwrap().file.as_mut().unwrap().bytes += 1;
    desk.comes(&doc);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. 1 question is new."));
    assert_eq!(desk.step(), at_question(QuestionId::Collision(key(1))));
    assert_eq!(desk.given(&row(1)), Some(("feature", By::User)));

    // Two folders are three now, and a second video is damaged too: 2 questions, one after the other.
    let mut desk = Desk::opens("everything");
    desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
    let mut doc = document("everything");
    doc.folder.as_mut().unwrap().new = "Seven Quiet Kettles".to_string();
    doc.titles[0].items.iter_mut().find(|item| item.id == file(1)).unwrap().file.as_mut().unwrap().bytes += 1;
    desk.told(changes);
    desk.comes(&doc);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. 2 questions are new."));
    assert_eq!(desk.step(), at_question(QuestionId::Folder));
    desk.choose(FOLDER_ID, "new");
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Collision(key(1))));

    // The list does not lead past the second one either, though every question was reached before.
    desk.choose(&file(1), "keep_both");
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    desk.press(Press::Later);
    desk.told(|job| job.title = Some("Kettles".to_string()));
    desk.open(&document("everything"));
    doc.folder.as_mut().unwrap().new = "Seven Quiet Kettles (2009)".to_string();
    doc.titles[0].items.iter_mut().find(|item| item.id == file(1)).unwrap().file.as_mut().unwrap().bytes += 1;
    desk.comes(&doc);
    assert_eq!(desk.step(), at_question(QuestionId::Folder));
    desk.choose(FOLDER_ID, "new");
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!(desk.step(), at_question(QuestionId::Collision(key(1))));
}

/// The open question is gone, and the one after it takes no answer, since the copy lacks each of its videos. It opens
/// all the same, once: only then do "Change" and "Go to the question" on the last page lead back to it.
#[test]
fn a_question_without_an_answer_is_seen_before_the_last_page_names_it() {
    let which_version = at_question(QuestionId::Titles);
    let mut ways = Vec::new();
    for name in ["whole-copy", "too-short-beside"] {
        let mut doc = asks_which_movie(name);
        doc.titles.iter_mut().for_each(|title| title.missing_from_copy = true);
        let mut desk = Desk::of(doc.clone());
        assert_eq!(desk.step(), at_question(QuestionId::Identity), "{name}");
        doc.points.remove(0);
        desk.told(changes);
        desk.comes(&doc);

        // Next leads on from it.
        let seen = desk.to_the_end(&[]);
        let last = desk.end();
        let rows = last.blocks.iter().flat_map(|block| &block.rows);
        let change = rows.filter_map(|row| Some(("Change", row.change.clone()?)));
        let go_to = last.missing.iter().filter_map(|missing| Some(("Go to the question", missing.at.clone()?)));
        for (button, step) in change.chain(go_to).filter(|(_, step)| *step == which_version) {
            assert!(desk.page().offers(&Press::Open(step.clone())), "{name}: {button} leads nowhere");
            desk.press(Press::Open(step));
            assert_eq!(desk.step(), which_version, "{name}: {button}");
            desk.next();
            assert_eq!(desk.step(), Step::LookItOver, "{name}: {button}");
            ways.push(button);
        }
        assert_eq!(seen, [which_version.clone()], "{name}");
    }
    assert!(ways.contains(&"Change") && ways.contains(&"Go to the question"), "{ways:?}");
}

/// The user picks another movie. What that settles is no news of the disc.
#[test]
fn another_movie_is_no_news_of_the_disc() {
    let mut desk = Desk::opens("too-short");
    desk.choose(WHOLE_ID, "another_movie");
    desk.next();
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    desk.ok(results(&[found(900_007, "Kettles, Again")]));
    desk.choose(IDENTITY_ID, "movie 900007");
    desk.next();
    let mut doc = made_for(document("too-short"), TmdbKind::Movie, 900_007);
    doc.points.clear();
    desk.comes(&doc);
    assert_eq!((desk.notice(), desk.step()), (None, Step::LookItOver));
    assert_eq!(desk.given(WHOLE_ID), None);
}

/// The same where the answer about the folder goes with the movie (RP-E19): its question opens again, and says what it
/// asks.
#[test]
fn a_folder_that_goes_with_the_movie_is_no_news() {
    let mut doc = asks_which_movie("everything");
    let mut desk = Desk::of(doc.clone());
    desk.choose(IDENTITY_ID, "movie 900001");
    desk.next();
    desk.choose(FOLDER_ID, "new");
    desk.next();
    desk.press(Press::Open(at_question(QuestionId::Identity)));
    desk.choose(IDENTITY_ID, "movie 900005");
    desk.next();
    assert_eq!(desk.last().payload["identity"]["id"], json!(900_005));
    doc.folder.as_mut().unwrap().new = "Kettles, Again (1994)".to_string();
    desk.comes(&made_for(doc, TmdbKind::Movie, 900_005));
    assert_eq!((desk.given(FOLDER_ID), desk.step()), (None, at_question(QuestionId::Folder)));
    assert_eq!(desk.notice(), None);
}

/// Two documents come without a press between them. The page says what is new since the last press, not since the last
/// document.
#[test]
fn news_stays_until_the_next_press() {
    let one_is_new = "Something changed on this disc. 1 question is new.";
    let answered = || {
        let mut desk = Desk::opens("everything");
        desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
        desk
    };
    let mut other = document("everything");
    let item = other.titles[0].items.iter_mut().find(|item| item.id == file(1)).unwrap();
    item.file.as_mut().unwrap().bytes += 1;
    let mut third = other.clone();
    third.titles[0].seconds = Some(7_921);

    let mut desk = answered();
    desk.told(changes);
    desk.comes(&other);
    assert_eq!(desk.notice().as_deref(), Some(one_is_new));
    desk.told(|job| job.title = Some("Kettles".to_string()));
    desk.comes(&third);
    assert_eq!((desk.notice().as_deref(), desk.kinds().len()), (Some(one_is_new), 3));
    // A press takes it away.
    desk.choose(&file(1), "keep_both");
    assert_eq!(desk.notice(), None);

    // A request that fails after it says so too.
    let mut desk = answered();
    desk.told(changes);
    desk.comes(&other);
    desk.told(|job| job.title = Some("Kettles".to_string()));
    desk.refuses(RefusalCode::Busy, None);
    assert_eq!(desk.notice().as_deref(), Some(one_is_new));
    desk.wait(3);
    desk.refuses(RefusalCode::Busy, None);
    let notice = desk.page().notice.unwrap();
    assert_eq!((notice.text, notice.again), (format!("{one_is_new} {BUSY}"), true));
    // "Try again" is a press.
    desk.press(Press::Again);
    assert_eq!((desk.notice(), desk.kinds().len()), (None, 5));

    // The question that lost its answer is gone with the next document. Then none is new, and still an answer went.
    let mut desk = answered();
    desk.told(changes);
    desk.comes(&other);
    desk.told(|job| job.title = Some("Kettles".to_string()));
    other.points.retain(|point| point.kind != PointKind::Collision);
    other.titles[0].items.retain(|item| item.id != file(1));
    desk.comes(&other);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc."));
}

/// Whoever pressed something on the page before it did not see what the new one says.
#[test]
fn news_stays_until_a_press_on_its_page() {
    let still_fits = Some("Something changed on this disc. Your answers still fit.");
    let mut other = document("everything");
    other.titles[0].seconds = Some(7_921);
    for press in [Press::Back, Press::Later, Press::ToStatus] {
        let mut desk = answered_two();
        let page = desk.number();
        desk.told(changes);
        desk.comes(&other);
        assert_eq!((desk.notice().as_deref(), desk.step()), (still_fits, at_question(QuestionId::Sound(key(1)))));
        desk.press_on(page, press.clone());
        if press != Press::Back {
            desk.open(&document("everything"));
        }
        assert_eq!(desk.notice().as_deref(), still_fits, "{press:?}");
        // Here it was read.
        desk.press(press.clone());
        if press != Press::Back {
            desk.open(&document("everything"));
        }
        assert_eq!(desk.notice(), None, "{press:?}");
    }

    // The engine says that the disc changed, and the document is the same. The page that says so is another one too.
    let mut desk = Desk::opens("everything");
    desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
    desk.press(Press::Send);
    desk.refuses(RefusalCode::OutOfDate, None);
    let page = desk.number();
    desk.comes(&a_moment_later(&document("everything")));
    assert_eq!((desk.notice().as_deref(), desk.step()), (still_fits, Step::LookItOver));
    desk.press_on(page, Press::Back);
    assert_eq!((desk.notice().as_deref(), desk.step()), (still_fits, at_question(QuestionId::Damage)));
}

/// Next was pressed at a question that the new document does not have. Another one opens, and nobody has seen it yet:
/// the press was not about it, so nothing of it is taken.
#[test]
fn a_question_that_is_gone_takes_no_press_along() {
    let mut desk = Desk::opens("everything");
    desk.choose(FOLDER_ID, "new");
    desk.next();
    desk.choose(&row(2), "cut");
    desk.types(&row(2), "Harbour Cut");
    desk.told(changes);
    desk.next();
    assert_eq!(desk.kinds(), ["review", "review"]);
    let mut doc = document("everything");
    doc.points.retain(|point| point.kind != PointKind::Titles);
    desk.comes(&doc);
    assert_eq!(desk.step(), at_question(QuestionId::Sound(key(1))));
    let fields = desk.talk().question().unwrap().fields;
    assert!(fields.iter().any(|field| field.proposed.is_some()), "it has something to take");
    assert!(fields.iter().all(|field| field.given.is_none()), "{fields:?}");
    assert!(desk.notice().unwrap().starts_with("Something changed on this disc."));
}

/// The disc changes while the question asks whether to delete the copy, or to replace a file.
#[test]
fn a_yes_is_to_what_the_page_shows() {
    let mut other = document("everything");
    other.titles[0].seconds = Some(7_921);
    let mut deletes = Desk::opens("everything");
    deletes.press(Press::Delete);
    let mut replaces = Desk::opens("everything");
    replaces.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
    replaces.press(Press::Open(at_question(QuestionId::Collision(key(1)))));
    replaces.choose(&file(1), "replace");
    replaces.next();
    for mut desk in [deletes, replaces] {
        assert!(desk.is_sure());
        let before = desk.kinds().len();
        desk.told(changes);
        assert_eq!((desk.kinds().len(), desk.last().kind), (before + 1, "review"));
        // While the document is on its way a yes does nothing.
        assert!(desk.button(&Press::Sure(true)).is_off);
        assert_eq!(desk.press(Press::Sure(true)), []);
        assert_eq!((desk.kinds().len(), desk.is_sure()), (before + 1, true));
        // The document is another one: the question goes, and has to be asked again.
        desk.comes(&other);
        assert!(!desk.is_sure());
        assert!(desk.notice().unwrap().starts_with("Something changed on this disc."));
        assert!(!desk.kinds().iter().any(|kind| ["discard", "review_action"].contains(kind)));
        assert!(desk.talk().agreed.is_empty());
    }
    // It is the same one: the question stays, and the yes counts.
    let mut desk = Desk::opens("everything");
    desk.press(Press::Delete);
    desk.told(changes);
    desk.comes(&a_moment_later(&document("everything")));
    assert!(desk.is_sure());
    desk.press(Press::Sure(true));
    assert_eq!((desk.last().kind, &desk.last().payload["stamp"]), ("discard", &json!("another")));
}

/// The answers had a stamp of an older document.
#[test]
fn an_out_of_date_answer_starts_from_the_new_document() {
    let sent = || {
        let mut desk = Desk::opens("everything");
        desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
        desk.press(Press::Send);
        assert_eq!(desk.kinds(), ["review", "review_action"]);
        desk.refuses(RefusalCode::OutOfDate, None);
        assert_eq!(desk.kinds(), ["review", "review_action", "review"]);
        assert!(is_waiting_line(&desk));
        desk
    };
    let mut desk = sent();
    let mut doc = document("everything");
    doc.stamp = Some("another".to_string());
    desk.comes(&doc);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. Your answers still fit."));
    assert_eq!((desk.step(), desk.kinds().len()), (Step::LookItOver, 3), "nothing is sent by itself");
    desk.press(Press::Send);
    assert_eq!(desk.last().payload["stamp"], json!("another"));

    let mut desk = sent();
    doc.titles[0].items.iter_mut().find(|item| item.id == file(1)).unwrap().file.as_mut().unwrap().bytes += 1;
    desk.comes(&doc);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. 1 question is new."));
    assert_eq!((desk.step(), desk.kinds().len()), (at_question(QuestionId::Collision(key(1))), 3));

    // A deletion too. The question is asked again, from the start.
    let mut desk = Desk::opens("damaged");
    desk.press(Press::Delete);
    desk.press(Press::Sure(true));
    desk.refuses(RefusalCode::OutOfDate, None);
    assert_eq!(desk.kinds(), ["review", "discard_preview", "discard", "review"]);
    let mut doc = document("damaged");
    doc.stamp = Some("another".to_string());
    desk.comes(&doc);
    assert!(!desk.is_sure() && desk.notice().is_some());
    assert_eq!(desk.kinds().len(), 4);
}

#[test]
fn its_own_answers_are_told_by_the_reply() {
    let thanks = "Thank you. lazymkv goes on with Seven Quiet Kettles.";
    let deleted = "The copy of Seven Quiet Kettles is deleted.";
    let answered: fn(&mut JobSummary) = |job| job.answered = true;
    let discarded: fn(&mut JobSummary) = |job| job.state = State::Discarded;
    for change in [answered, goes_on, discarded] {
        let mut desk = Desk::opens("nothing-asked");
        desk.press(Press::Send);
        assert_eq!(desk.told(change), []);
        assert!(is_waiting_line(&desk));
        assert_eq!(desk.kinds(), ["review", "review_action"]);
        assert_eq!(desk.ok(Value::Null), left(thanks));
        assert_eq!(desk.told(|job| job.answered = false), []);
        assert_eq!(desk.reviews.page(&Link::Live, &SampleClock), None);

        let mut desk = Desk::opens("nothing-asked");
        desk.press(Press::Delete);
        desk.press(Press::Sure(true));
        assert_eq!(desk.told(change), []);
        assert_eq!(desk.ok(Value::Null), left(deleted));
        assert_eq!(desk.told(|job| job.answered = false), []);
    }
    // The answers were refused after all, and the job's line had told of the end meanwhile.
    let mut desk = Desk::opens("nothing-asked");
    desk.press(Press::Send);
    desk.told(goes_on);
    assert_eq!(desk.refuses(RefusalCode::NotSaved, None), left("Seven Quiet Kettles needs no answer any more."));
}

#[test]
fn an_end_that_was_not_its_own() {
    let no_more = "Seven Quiet Kettles needs no answer any more.";
    let deleted = "The copy of Seven Quiet Kettles is deleted.";
    let open = || Desk::opens("everything");
    assert_eq!(open().told(|job| job.answered = true), left(no_more));
    assert_eq!(open().told(goes_on), left(no_more));
    assert_eq!(open().told(|job| job.state = State::Discarded), left(deleted));
    for code in [RefusalCode::NotWaiting, RefusalCode::NoJob] {
        let mut desk = Desk::opens("nothing-asked");
        desk.press(Press::Send);
        assert_eq!(desk.refuses(code, None), left(no_more), "{code:?}");
        let mut desk = Desk::opens("nothing-asked");
        desk.press(Press::Delete);
        desk.press(Press::Sure(true));
        assert_eq!(desk.refuses(code, None), left(no_more), "{code:?}");
        let mut desk = Desk::with(&[document("nothing-asked")]);
        desk.open(&document("nothing-asked"));
        assert_eq!(desk.refuses(code, None), left(no_more), "{code:?}");
    }
    // Answered already: the engine has told of the job before it says so, also while these answers were on their way.
    let mut desk = Desk::opens("nothing-asked");
    desk.press(Press::Send);
    assert_eq!(desk.told(|job| job.answered = true), []);
    assert_eq!(desk.refuses(RefusalCode::AnsweredAlready, None), left(no_more));
    // A disc without a movie, before and after its document. A sentence begins with a large letter.
    let mut desk = Desk::with(&[document("unknown")]);
    desk.open(&document("unknown"));
    assert_eq!(desk.told(goes_on), left("The disc \"KETTLES\" needs no answer any more."));
    let mut desk = Desk::opens("unknown");
    let deleted = "The copy of the disc \"KETTLES\" is deleted.";
    assert_eq!(desk.told(|job| job.state = State::Discarded), left(deleted));

    // One that ends while its page is hidden changes no page.
    let mut desk = open();
    desk.press(Press::Later);
    assert_eq!(desk.told(goes_on), []);
    assert!(desk.reviews.talks.is_empty());
    // One that asks nothing opens the status, and its conversation is forgotten.
    assert_eq!(desk.open(&document("everything")), [Wants::Leave(None)]);
    let mut desk = open();
    desk.press(Press::Later);
    desk.jobs[0].answered = true;
    assert_eq!(desk.open(&document("everything")), [Wants::Leave(None)]);
    assert!(desk.reviews.talks.is_empty());
    // The document of a movie that is in the library is none for this page.
    let mut desk = Desk::with(&[document("kettles")]);
    desk.open(&document("kettles"));
    let mut doc = document("kettles");
    doc.held = lazymkv_core::review_doc::HeldAs::Filed;
    assert_eq!(desk.comes(&doc), left(no_more));
}

/// The engine says that the disc was answered already, and its line of the job does not say so. Whoever gave the
/// answers here keeps them until it does.
#[test]
fn answered_already_is_believed_when_the_job_says_so() {
    let said = "This disc was answered already.";
    let no_more = "Seven Quiet Kettles needs no answer any more.";
    let answered = || {
        let mut desk = Desk::opens("everything");
        desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
        desk
    };
    let mut desk = answered();
    desk.press(Press::Send);
    assert_eq!(desk.refuses(RefusalCode::AnsweredAlready, None), []);
    assert_eq!(desk.kinds(), ["review", "review_action", "review"]);
    desk.comes(&a_moment_later(&document("everything")));
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. Your answers still fit."));
    assert_eq!((desk.step(), desk.given(&file(1))), (Step::LookItOver, Some(("keep_both", By::User))));
    desk.press(Press::Send);
    assert_eq!(desk.ok(Value::Null), left("Thank you. lazymkv goes on with Seven Quiet Kettles."));

    // The document is refused the same way. The page says so, and nothing more goes out by itself.
    for sends in [&[Press::Send][..], &[Press::Delete, Press::Sure(true)]] {
        let mut desk = answered();
        sends.iter().for_each(|press| assert_eq!(desk.press(press.clone()), []));
        desk.refuses(RefusalCode::AnsweredAlready, None);
        assert_eq!(desk.last().kind, "review");
        assert_eq!(desk.refuses(RefusalCode::AnsweredAlready, None), []);
        let notice = desk.page().notice.unwrap();
        assert_eq!((notice.text.as_str(), notice.again), (said, true));
        assert_eq!((desk.step(), desk.given(&file(1))), (Step::LookItOver, Some(("keep_both", By::User))));
        let count = desk.kinds().len();
        desk.wait(20);
        assert_eq!(desk.kinds().len(), count);
        desk.press(Press::Again);
        assert_eq!((desk.kinds().len(), desk.last().kind), (count + 1, "review"));
        desk.refuses(RefusalCode::AnsweredAlready, None);
        // Then the job's line comes.
        assert_eq!(desk.told(|job| job.answered = true), left(no_more));
    }
    // A search that is refused so is no end either.
    let mut desk = Desk::opens("unknown");
    desk.choose(IDENTITY_ID, "movie 900004");
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    assert_eq!(desk.refuses(RefusalCode::AnsweredAlready, None), []);
    assert_eq!(desk.given(IDENTITY_ID), Some(("movie 900004", By::User)));
    assert_eq!(desk.kinds(), ["review", "identity_search", "review"]);
}

/// The document never comes: "Answer later", and "Answer" again.
#[test]
fn a_page_that_opens_again_asks_again() {
    let doc = document("everything");
    let mut desk = Desk::with(&[doc.clone()]);
    desk.open(&doc);
    let first = desk.last().id;
    desk.press(Press::Later);
    desk.open(&doc);
    assert_eq!(desk.kinds(), ["review", "review"]);
    assert!(desk.page().notice.is_none());
    // The first one comes after all, and nobody waits for it.
    assert_eq!(desk.answers(first, Ok(json!(doc))), Some(vec![]));
    assert_eq!(desk.page().body, Body::Wait);
    desk.comes(&doc);
    assert_eq!(desk.step(), at_question(QuestionId::Folder));
    // A later one too, and one that was refused.
    desk.told(changes);
    desk.press(Press::Later);
    desk.open(&doc);
    assert_eq!(desk.kinds().len(), 4);
    desk.refuses(RefusalCode::NotSaved, None);
    assert!(desk.page().notice.unwrap().again);
    desk.press(Press::Later);
    desk.open(&doc);
    assert_eq!((desk.kinds().len(), desk.notice()), (5, None));
    desk.comes(&doc);
    assert!(!desk.button(&Press::Next).is_off);
}

/// The text window with the questions about the disc, and the status page behind it.
fn to_the_window() -> [Wants; 2] {
    [Wants::OpenSheet(JOB.into()), Wants::Leave(None)]
}

/// What has the app ask for a document by itself.
const NEWS: [(&str, fn(&mut Desk) -> Vec<Wants>); 3] = [
    // The engine tells of the job then too, and says the same of it.
    ("the disc was taken out", |desk| desk.told(|_| {})),
    ("the job changed", |desk| desk.told(changes)),
    ("a new connection", |desk| {
        desk.lose();
        desk.connect()
    }),
];

/// RP-E62. Nobody knows any more that they wait for a text window which opens after hours.
#[test]
fn a_show_that_nobody_waits_for_opens_no_window() {
    let show = document("a-show");
    for (name, comes) in NEWS {
        // The document was refused, also the second time, and "Try again" stands there.
        let mut desk = Desk::with(std::slice::from_ref(&show));
        desk.open(&show);
        desk.refuses(RefusalCode::Busy, None);
        desk.wait(3);
        desk.refuses(RefusalCode::Busy, None);
        assert!(desk.page().notice.is_some_and(|notice| notice.again), "{name}");
        assert_eq!(comes(&mut desk), [], "{name}");
        // It is asked for once more where the engine has too much to do, and nobody pressed anything for that either.
        desk.refuses(RefusalCode::Busy, None);
        desk.wait(3);
        assert_eq!(desk.kinds(), ["review"; 4], "{name}");
        assert_eq!(desk.comes(&show), [Wants::Leave(None)], "{name}");
        assert!(desk.reviews.talks.is_empty(), "{name}");
        // "Answer" on the status page is a press.
        desk.open(&show);
        assert_eq!(desk.comes(&show), to_the_window(), "{name}");
    }

    // The disc was a movie's for lazymkv, and is a show's now. No press meanwhile waits for that: Next is off until the
    // document is there.
    for press in [Press::Fold, Press::Back, Press::Next] {
        let mut desk = Desk::opens("kettles");
        desk.told(changes);
        desk.press(press.clone());
        assert_eq!(desk.kinds(), ["review", "review"], "{press:?}");
        assert_eq!(desk.comes(&show), [Wants::Leave(None)], "{press:?}");
    }
    // Nor does one that only has an old document asked for again.
    let mut desk = Desk::opens("versions");
    desk.types(&row(2), "Ext");
    desk.told(changes);
    assert_eq!(desk.kinds(), ["review"]);
    desk.choose(&row(3), "not_wanted");
    assert_eq!(desk.kinds(), ["review", "review"]);
    assert_eq!(desk.comes(&show), [Wants::Leave(None)]);
    // The answers were made with an old document, and the app asks for the new one.
    let mut desk = Desk::opens("nothing-asked");
    desk.press(Press::Send);
    desk.refuses(RefusalCode::OutOfDate, None);
    assert_eq!(desk.comes(&show), [Wants::Leave(None)]);
    // It asks for one more where that one was made for another movie than the answers have.
    let mut desk = Desk::opens("guessed");
    desk.next();
    desk.press(Press::Send);
    desk.refuses(RefusalCode::OutOfDate, None);
    assert_eq!(desk.comes(&made_for(document("guessed"), TmdbKind::Movie, 900_005)), []);
    assert_eq!(desk.last().payload["identity"], json!({"kind": "movie", "id": 900_001}));
    assert_eq!(desk.comes(&show), [Wants::Leave(None)]);
    // So does the refusal of a search, which comes after Next was pressed and had its document.
    let mut desk = Desk::opens("guessed");
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    let search = desk.last().id;
    desk.reviews.hide();
    desk.told(changes);
    assert!(desk.reviews.opens_again(JOB));
    desk.next();
    assert_eq!(desk.comes(&document("guessed")), []);
    desk.answers(search, Err(refused(RefusalCode::AnsweredAlready, None)));
    assert_eq!(desk.kinds(), ["review", "identity_search", "review", "review"]);
    assert_eq!(desk.comes(&show), [Wants::Leave(None)]);
}

/// RP-E62. "Answer" waits for the document until the user does something else on the page. Then the document counts as
/// one that the app asked for by itself.
#[test]
fn whoever_does_something_else_waits_for_no_window() {
    let (doc, show) = (document("everything"), document("a-show"));
    let ways: [(&str, fn(&mut Desk)); 5] = [
        ("an answer", |desk| desk.choose(&row(2), "not_wanted")),
        ("a text", |desk| desk.types(&row(2), "Extended")),
        ("Back", |desk| assert_eq!(desk.press(Press::Back), [])),
        ("another page", |desk| {
            desk.reviews.hide();
            assert!(desk.reviews.opens_again(JOB));
        }),
        ("Keep it", |desk| assert_eq!(desk.press(Press::Sure(false)), [])),
    ];
    for (name, does) in ways {
        let mut desk = Desk::of(doc.clone());
        desk.choose(FOLDER_ID, "new");
        desk.next();
        desk.choose(&row(2), "cut");
        if name == "Keep it" {
            desk.press(Press::Delete);
        }
        desk.press(Press::Later);
        desk.told(changes);
        desk.open(&doc);
        assert_eq!(desk.last().kind, "review", "{name}");
        does(&mut desk);
        assert_eq!(desk.comes(&show), [Wants::Leave(None)], "{name}");
    }
}

/// The other half of RP-E62: each press that a text window answers.
#[test]
fn a_show_opens_the_window_for_a_press_that_waits() {
    let (doc, show) = (document("kettles"), document("a-show"));
    // "Try again", after the app had asked by itself.
    let mut desk = Desk::opens("kettles");
    desk.told(changes);
    desk.refuses(RefusalCode::NotSaved, None);
    desk.press(Press::Again);
    assert_eq!(desk.comes(&show), to_the_window());
    // "Answer", while a document is on its way that the app had asked for by itself, or is asked for in a moment.
    for is_busy in [false, true] {
        let mut desk = Desk::opens("kettles");
        desk.told(changes);
        if is_busy {
            desk.refuses(RefusalCode::Busy, None);
        }
        desk.press(Press::Later);
        desk.open(&doc);
        desk.wait(3);
        assert_eq!(desk.kinds().len(), 3, "{is_busy}");
        assert_eq!(desk.comes(&show), to_the_window(), "{is_busy}");
    }
    // A click on a message about the disc, while its page is shown and the app had asked by itself.
    let mut desk = Desk::opens("kettles");
    desk.told(changes);
    assert!(desk.reviews.stays_open(JOB));
    assert_eq!(desk.comes(&show), to_the_window());
    // Next, a later line of the list and the button that sends, while the document in hand is an old one.
    for press in [Press::Next, Press::Open(Step::LookItOver), Press::Send] {
        let mut desk = Desk::opens("guessed");
        // While the page is hidden nobody asks.
        desk.reviews.hide();
        desk.told(changes);
        assert!(desk.reviews.opens_again(JOB));
        desk.press(press.clone());
        assert_eq!(desk.kinds(), ["review", "review"], "{press:?}");
        // Also where the engine was busy at first.
        desk.refuses(RefusalCode::Busy, None);
        desk.wait(3);
        // And where the app has to ask for one more, since that one was made for another movie.
        assert_eq!(desk.comes(&made_for(document("guessed"), TmdbKind::Movie, 900_005)), [], "{press:?}");
        assert_eq!(desk.last().payload["identity"], json!({"kind": "movie", "id": 900_001}), "{press:?}");
        assert_eq!(desk.comes(&show), to_the_window(), "{press:?}");
    }
}

/// A movie and a show of the list of "unknown", as they are picked, each with the document that is made for it.
fn picks() -> [(&'static str, ReviewDoc); 2] {
    let movie = ReviewDoc { points: Vec::new(), ..made_for(document("unknown"), TmdbKind::Movie, 900_001) };
    [("movie 900001", movie), ("tv 900003", made_for(document("a-show"), TmdbKind::Tv, 900_003))]
}

/// `word` is still picked at the open question, and Next goes on with it once its document `doc` is there: a movie has
/// no other question, and a show leads to the text window.
fn goes_on_with(mut desk: Desk, word: &str, doc: &ReviewDoc, name: &str) {
    assert_eq!(desk.given(IDENTITY_ID), Some((word, By::User)), "{name}");
    assert_eq!(desk.step(), at_question(QuestionId::Identity), "{name}");
    desk.next();
    let (kind, id) = word.split_once(' ').unwrap();
    assert_eq!(desk.last().payload["identity"], json!({"kind": kind, "id": id.parse::<i64>().unwrap()}), "{name}");
    let wants = desk.comes(doc);
    if kind == "tv" {
        assert_eq!(wants, to_the_window(), "{name}");
    } else {
        assert_eq!((wants, desk.step()), (Vec::new(), Step::LookItOver), "{name}");
    }
}

/// RP-E62. What is only picked in the list stays what it is there: a pick. Next is what asks for its document.
#[test]
fn what_was_only_picked_is_not_asked_for() {
    let doc = document("unknown");
    let own = || Request::Review { job: JOB.into(), all: false, with: ReviewWith::default() };
    for (word, made) in picks() {
        let picked = || {
            let mut desk = Desk::opens("unknown");
            desk.choose(IDENTITY_ID, word);
            desk
        };
        for (news, comes) in &NEWS[1..] {
            let name = format!("{word}, {news}");
            let mut desk = picked();
            let before = desk.page().body;
            for _ in 0..2 {
                assert_eq!(comes(&mut desk), [], "{name}");
                assert_eq!(desk.last().request, own(), "{name}");
                assert_eq!(desk.comes(&a_moment_later(&doc)), [], "{name}");
                assert_eq!(desk.page().body, before, "{name}");
            }
            assert_eq!(desk.kinds(), ["review"; 3], "{name}");
            goes_on_with(desk, word, &made, &name);
        }
        // The pick is a press too, and has an old document asked for again.
        let mut desk = Desk::opens("unknown");
        desk.reviews.hide();
        desk.told(changes);
        assert!(desk.reviews.opens_again(JOB));
        desk.choose(IDENTITY_ID, word);
        assert_eq!((desk.kinds().len(), &desk.last().request), (2, &own()), "{word}");
        assert_eq!(desk.comes(&doc), [], "{word}");
        goes_on_with(desk, word, &made, word);
        // "Answer" on the status page, where the page was left with the pick.
        let mut desk = picked();
        desk.press(Press::Later);
        desk.told(changes);
        desk.open(&doc);
        assert_eq!((desk.kinds().len(), &desk.last().request), (2, &own()), "{word}");
        assert_eq!(desk.comes(&doc), [], "{word}");
        goes_on_with(desk, word, &made, word);
        // The disc itself is a show's by now, whatever was picked.
        let mut desk = picked();
        desk.told(changes);
        assert_eq!(desk.comes(&document("a-show")), [Wants::Leave(None)], "{word}");
        // "Try again", after Next and then a text in the search: that press is not the one that goes on. It asks about
        // the disc, so the page says what is new there.
        let mut other = doc.clone();
        other.titles[0].seconds = Some(7_921);
        let changed = "Something changed on this disc. Your answers still fit.";
        for (comes, notice) in [(&doc, None), (&other, Some(changed))] {
            let mut desk = picked();
            desk.next();
            desk.refuses(RefusalCode::NotSaved, None);
            desk.types(SEARCH, "Kettles");
            desk.press(Press::Again);
            assert_eq!(desk.last().request, own(), "{word}");
            assert_eq!((desk.comes(comes), desk.notice().as_deref()), (vec![], notice), "{word}");
            goes_on_with(desk, word, &made, word);
        }
    }
}

/// RP-E62. An engine that does not make the document of what was picked is not asked for it again before the answers go
/// out. It says then that the disc changed, and the document that it is asked for is called off. The one in hand is an
/// old one all the same.
#[test]
fn after_one_that_was_called_off_an_old_document_is_an_old_one() {
    let doc = ReviewDoc { points: Vec::new(), ..document("unknown") };
    let mut desk = Desk::of(document("unknown"));
    desk.choose(IDENTITY_ID, "movie 900001");
    desk.next();
    assert_eq!((desk.comes(&doc), desk.step()), (vec![], Step::LookItOver));
    desk.press(Press::Send);
    assert_eq!(desk.last().kind, "review_action");
    desk.refuses(RefusalCode::OutOfDate, None);
    assert_eq!(desk.last().payload["identity"], json!({"kind": "movie", "id": 900_001}));
    desk.press(Press::Back);
    let own = Request::Review { job: JOB.into(), all: false, with: ReviewWith::default() };
    assert_eq!(desk.last().request, own);
}

/// RP-E62. Next waits for the document of what was picked, and the user does something else. That document changes
/// nothing any more, whatever comes in its place, and Next is a new press.
#[test]
fn a_next_that_was_called_off_leads_nowhere() {
    let doc = document("unknown");
    let ways: [(&str, &str, fn(&mut Desk)); 7] = [
        ("another movie", "movie 900004", |desk| desk.choose(IDENTITY_ID, "movie 900004")),
        ("another show", "tv 900002", |desk| desk.choose(IDENTITY_ID, "tv 900002")),
        ("a text", "", |desk| desk.types(SEARCH, "Kettles")),
        ("Search", "", |desk| {
            desk.types(SEARCH, "Kettles");
            desk.press(Press::Search);
        }),
        ("an address", "movie 900011", |desk| {
            desk.types(SEARCH, "https://www.themoviedb.org/movie/900011");
            desk.press(Press::Search);
        }),
        ("Answer later", "", |desk| {
            desk.press(Press::Later);
            assert_eq!(desk.open(&document("unknown")), []);
        }),
        ("another page", "", |desk| {
            desk.reviews.hide();
            assert!(desk.reviews.opens_again(JOB));
        }),
    ];
    for (picked, made) in picks() {
        for (does, picked_then, way) in ways {
            let name = format!("{picked}, {does}");
            let word = if picked_then.is_empty() { picked } else { picked_then };
            let called_off = || {
                let mut desk = Desk::opens("unknown");
                desk.choose(IDENTITY_ID, picked);
                desk.next();
                let on_its_way = desk.last().id;
                way(&mut desk);
                (desk, on_its_way)
            };
            let made_then = match word.split_once(' ').unwrap() {
                _ if word == picked => made.clone(),
                ("tv", id) => made_for(document("a-show"), TmdbKind::Tv, id.parse().unwrap()),
                (_, id) => {
                    let made = made_for(doc.clone(), TmdbKind::Movie, id.parse().unwrap());
                    ReviewDoc { points: Vec::new(), ..made }
                }
            };
            // It comes, it is refused, or the engine has too much to do and is not asked for it again.
            let results = [Ok(json!(made)), Err(RefusalCode::NotSaved), Err(RefusalCode::Busy)];
            for result in results {
                let (mut desk, on_its_way) = called_off();
                let (before, count) = (desk.page(), desk.kinds().len());
                let result = result.map_err(|code| refused(code, None));
                assert_eq!(desk.answers(on_its_way, result), Some(Vec::new()), "{name}");
                assert_eq!(desk.wait(4), [], "{name}");
                assert_eq!((desk.page(), desk.kinds().len()), (before, count), "{name}");
                goes_on_with(desk, word, &made_then, &name);
            }
            // Nobody has to wait for it to go on.
            goes_on_with(called_off().0, word, &made_then, &name);
        }
    }
}

/// RP-E62. Next was pressed for a show, and the page asks what is to be done with the copy. From then on it is about
/// that show, whatever is picked there after it.
#[test]
fn a_page_about_a_show_ends_with_its_question() {
    let list = document("unknown").identity;
    let show = ReviewDoc { identity: list, ..made_for(document("a-show"), TmdbKind::Tv, 900_003) };
    let asks = ReviewDoc { not_ripped: 2, ..show.clone() };
    let of_the_show = json!({"kind": "tv", "id": 900_003});
    let about_the_show = || {
        let mut desk = Desk::opens("unknown");
        desk.choose(IDENTITY_ID, "tv 900003");
        desk.next();
        assert_eq!(desk.comes(&asks), []);
        desk
    };
    let mut desk = about_the_show();
    for (doc, wants) in [(&asks, vec![]), (&show, vec![Wants::Leave(None)])] {
        desk.told(changes);
        assert_eq!(desk.last().payload["identity"], of_the_show);
        assert_eq!(desk.comes(doc), wants);
    }
    for word in ["tv 900002", "movie 900001"] {
        let mut desk = about_the_show();
        desk.choose(IDENTITY_ID, word);
        desk.told(changes);
        assert_eq!(desk.last().payload["identity"], of_the_show, "{word}");
        assert_eq!(desk.comes(&asks), [], "{word}");
        assert_eq!(desk.given(IDENTITY_ID), Some((word, By::User)), "{word}");
        // Next asks for that one, and goes on with it.
        desk.next();
        let id = desk.last().payload["identity"]["id"].as_i64().unwrap();
        assert!(word.ends_with(&id.to_string()), "{word}: {id}");
        // The question about the copy is gone, so there is nothing left on the page of a show.
        let mut desk = about_the_show();
        desk.choose(IDENTITY_ID, word);
        desk.told(changes);
        assert_eq!(desk.comes(&show), [Wants::Leave(None)], "{word}");
    }
}

/// A search is answered when its question is not open any more.
#[test]
fn a_search_is_told_of_at_its_question() {
    let gone_on = || {
        let mut desk = Desk::opens("guessed");
        desk.types(SEARCH, "Kettles");
        desk.press(Press::Search);
        desk.next();
        assert_eq!(desk.step(), Step::LookItOver);
        desk
    };
    let mut desk = gone_on();
    let before = desk.page();
    for _ in 0..2 {
        desk.refuses(RefusalCode::Busy, None);
        desk.wait(3);
    }
    assert_eq!((desk.page(), desk.kinds().len()), (before.clone(), 3));
    for answer in [results(&[]), json!({"results": 7}), results(&[found(900_007, "Kettles, Again")])] {
        let mut desk = gone_on();
        desk.ok(answer);
        assert_eq!(desk.page(), before_with(&desk, &before));
    }
    // What it found is there when the question is opened again.
    let mut desk = gone_on();
    desk.ok(results(&[found(900_007, "Kettles, Again")]));
    desk.press(Press::Open(at_question(QuestionId::Identity)));
    let list = desk.group(IDENTITY_ID).answers;
    assert!(list.iter().any(|answer| answer.word == "movie 900007"), "{list:?}");
}

/// `page` with the number of the page of `desk`, since those of two apps say nothing of each other.
fn before_with(desk: &Desk, page: &ReviewPage) -> ReviewPage {
    ReviewPage { number: desk.number(), ..page.clone() }
}

#[test]
fn busy_is_asked_once_more() {
    let mut desk = Desk::with(&[document("everything")]);
    desk.open(&document("everything"));
    desk.refuses(RefusalCode::Busy, None);
    assert_eq!((desk.kinds().len(), desk.notice()), (1, None));
    assert_eq!(desk.page().sign.title, "One moment");
    desk.wait(2);
    assert_eq!(desk.kinds().len(), 1);
    desk.wait(1);
    assert_eq!(desk.kinds(), ["review", "review"]);
    desk.wait(20);
    assert_eq!(desk.kinds().len(), 2);
    desk.refuses(RefusalCode::Busy, None);
    desk.wait(20);
    assert_eq!((desk.kinds().len(), desk.notice().as_deref()), (2, Some(BUSY)));
    assert!(desk.page().notice.unwrap().again);
    // "Try again" begins anew, with a second try of its own.
    desk.press(Press::Again);
    assert_eq!((desk.kinds().len(), desk.notice()), (3, None));
    desk.refuses(RefusalCode::Busy, None);
    desk.wait(3);
    desk.comes(&document("everything"));
    assert_eq!(desk.step(), at_question(QuestionId::Folder));

    // The same on the way to the next question: "Try again" goes on where Next was pressed.
    let mut desk = Desk::opens("guessed");
    desk.choose(IDENTITY_ID, "movie 900005");
    desk.next();
    desk.refuses(RefusalCode::Busy, None);
    assert!(is_waiting_line(&desk));
    desk.wait(3);
    desk.refuses(RefusalCode::Busy, None);
    assert_eq!((desk.notice().as_deref(), is_waiting_line(&desk)), (Some(BUSY), false));
    desk.press(Press::Again);
    let mut doc = made_for(document("guessed"), TmdbKind::Movie, 900_005);
    doc.points.clear();
    assert_eq!(desk.last().payload["identity"]["id"], json!(900_005));
    desk.comes(&doc);
    assert_eq!(desk.step(), Step::LookItOver);

    // And for a search.
    let mut desk = Desk::opens("unknown");
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    desk.refuses(RefusalCode::Busy, None);
    assert!(desk.asked().search.unwrap().waits);
    desk.wait(3);
    assert_eq!(desk.kinds(), ["review", "identity_search", "identity_search"]);
    desk.refuses(RefusalCode::Busy, None);
    // It says so where the search is, and "Search" is the button for it.
    let search = desk.asked().search.unwrap();
    assert_eq!((search.said.as_deref(), search.waits, desk.page().notice), (Some(BUSY), false, None));
    desk.press(Press::Search);
    let query = "Kettles".to_string();
    assert_eq!(desk.last().request, Request::IdentitySearch { job: JOB.into(), query });

    // Answers and a deletion are never sent again by themselves.
    let mut desk = Desk::opens("nothing-asked");
    desk.press(Press::Send);
    desk.refuses(RefusalCode::Busy, None);
    desk.wait(20);
    assert_eq!((desk.kinds().len(), desk.notice().as_deref()), (2, Some(BUSY)));
    assert!(!desk.button(&Press::Send).is_off);
}

/// The second try waits for a time of the PC's clock, and somebody sets the clock back by an hour.
#[test]
fn a_clock_that_is_set_back_holds_no_second_try() {
    let mut desk = Desk::with(&[document("unknown")]);
    desk.open(&document("unknown"));
    desk.refuses(RefusalCode::Busy, None);
    desk.now -= 3_600;
    desk.wait(1);
    assert_eq!(desk.kinds(), ["review", "review"]);
    desk.comes(&document("unknown"));
    desk.types(SEARCH, "Kettles");
    desk.press(Press::Search);
    desk.refuses(RefusalCode::Busy, None);
    desk.now -= 3_600;
    desk.wait(1);
    assert_eq!(desk.kinds(), ["review", "review", "identity_search", "identity_search"]);
}

/// The engine tells of the job before it answers. Meanwhile another disc's page was opened, and this one again.
#[test]
fn a_page_that_is_sending_opens_again() {
    let (first, second) = (document("nothing-asked"), disc("kettles", "job-2"));
    let mut desk = Desk::with(&[first.clone(), second.clone()]);
    desk.open(&first);
    desk.comes(&first);
    desk.press(Press::Send);
    let answers = desk.last().id;
    desk.press(Press::Later);
    desk.open(&second);
    desk.comes(&second);
    assert_eq!(desk.told(|job| job.answered = true), []);
    assert_eq!(desk.open(&first), []);
    let send = desk.button(&Press::Send);
    assert_eq!((send.label, send.waits, send.is_off), ("One moment", true, true));
    assert_eq!(desk.kinds(), ["review", "review_action", "review"]);
    let thanks = left("Thank you. lazymkv goes on with Seven Quiet Kettles.");
    assert_eq!(desk.answers(answers, Ok(Value::Null)), Some(thanks));
}

/// Everything that the user gave, and what is on the page.
fn kept(desk: &Desk) -> (Step, Vec<(String, bool)>, BTreeMap<String, String>) {
    let list = desk.page().list.into_iter().map(|line| (line.name, line.done)).collect();
    (desk.step(), list, desk.talk().typed.clone())
}

#[test]
fn a_lost_engine_costs_no_answer() {
    let states: [(&str, fn(&mut Desk)); 7] = [
        ("at a question", |_| {}),
        ("a text", |desk| {
            desk.press(Press::Back);
            desk.choose(&row(2), "cut");
            desk.types(&row(2), "Ext");
        }),
        ("a document on its way", |desk| {
            desk.told(changes);
        }),
        ("a second try", |desk| {
            desk.told(changes);
            desk.refuses(RefusalCode::Busy, None);
        }),
        ("the end", |desk| {
            desk.to_the_end(&[(&file(1), "keep_both"), (DAMAGE_ID, "use")]);
        }),
        ("the second question", |desk| {
            desk.press(Press::Open(at_question(QuestionId::Folder)));
            desk.press(Press::Delete);
        }),
        ("a refusal", |desk| {
            desk.told(changes);
            desk.refuses(RefusalCode::NotSaved, None);
        }),
    ];
    for (name, state) in states {
        let mut desk = answered_two();
        state(&mut desk);
        let before = kept(&desk);
        desk.lose();
        assert_eq!(kept(&desk), before, "{name}");
        let page = desk.page();
        assert!(!page.sign.lit);
        let sentence = "lazymkv is not running. A disc you put in now is not copied. Your answers are kept.";
        assert_eq!(page.notice.unwrap().text, sentence, "{name}");
        let on: Vec<Press> = page.buttons.into_iter().filter(|button| !button.is_off).map(|each| each.press).collect();
        assert!(on.iter().all(|press| [Press::Later, Press::Back].contains(press)), "{name}: {on:?}");
        // Nothing can be pressed that asks the engine, and time does not either.
        let count = desk.kinds().len();
        for press in [Press::Next, Press::Send, Press::Delete, Press::Sure(true), Press::Again, Press::Search] {
            assert_eq!(desk.press(press), [], "{name}");
        }
        desk.wait(10);
        assert_eq!((desk.kinds().len(), kept(&desk)), (count, before.clone()), "{name}");
        // Then the document is asked for again.
        assert_eq!(desk.connect(), [], "{name}");
        let asked: Vec<&str> = desk.kinds().split_off(count);
        match name {
            "a text" => assert_eq!(asked, Vec::<&str>::new()),
            "the second question" => assert_eq!(asked, ["review", "discard_preview"]),
            _ => assert_eq!(asked, ["review"], "{name}"),
        }
        assert!(desk.page().sign.lit);
        let review = desk.sent.iter().rev().find(|sent| sent.kind == "review").unwrap().id;
        if name != "a text" {
            assert_eq!(desk.answers(review, Ok(json!(document("everything")))), Some(vec![]), "{name}");
        }
        assert_eq!((kept(&desk), desk.notice()), (before, None), "{name}");
    }
    // Before the first document too.
    let mut desk = Desk::with(&[document("everything")]);
    desk.open(&document("everything"));
    desk.lose();
    let page = desk.page();
    assert_eq!(page.notice.unwrap().text, "lazymkv is not running. A disc you put in now is not copied.");
    desk.connect();
    assert_eq!(desk.kinds(), ["review", "review"]);
    desk.comes(&document("everything"));
    assert_eq!(desk.step(), at_question(QuestionId::Folder));
    // The job ended while nobody was connected.
    desk.lose();
    desk.jobs.clear();
    assert_eq!(desk.connect(), left("Seven Quiet Kettles needs no answer any more."));
}

#[test]
fn a_loss_while_it_sends() {
    let thanks = "Thank you. lazymkv goes on with Seven Quiet Kettles.";
    let deleted = "The copy of Seven Quiet Kettles is deleted.";
    let approval = || {
        let mut desk = Desk::opens("nothing-asked");
        desk.press(Press::Send);
        desk.lose();
        assert!(desk.page().buttons.iter().all(|button| !button.waits));
        desk
    };
    let deletion = || {
        let mut desk = Desk::opens("nothing-asked");
        desk.press(Press::Delete);
        desk.press(Press::Sure(true));
        desk.lose();
        desk
    };
    // Answered, or gone on.
    let mut desk = approval();
    desk.jobs[0].answered = true;
    assert_eq!(desk.connect(), left(thanks));
    let mut desk = approval();
    goes_on(&mut desk.jobs[0]);
    assert_eq!(desk.connect(), left(thanks));
    // Discarded, or not listed any more.
    for lose in [approval, deletion] {
        let mut desk = lose();
        desk.jobs[0].state = State::Discarded;
        assert_eq!(desk.connect(), left(deleted));
        // Nobody knows what became of it.
        let mut desk = lose();
        desk.jobs.clear();
        assert_eq!(desk.connect(), left("Seven Quiet Kettles needs no answer any more."));
    }
    let mut desk = deletion();
    goes_on(&mut desk.jobs[0]);
    assert_eq!(desk.connect(), left("Seven Quiet Kettles needs no answer any more."));
    // Still held: nothing was taken, and nothing is sent again by itself.
    let mut desk = approval();
    assert_eq!(desk.connect(), []);
    assert_eq!(desk.kinds(), ["review", "review_action", "review"]);
    desk.comes(&document("nothing-asked"));
    desk.wait(30);
    assert_eq!((desk.kinds().len(), desk.step()), (3, Step::LookItOver));
    assert!(!desk.button(&Press::Send).is_off);
    desk.press(Press::Send);
    assert_eq!(desk.ok(Value::Null), left(thanks));
    let mut desk = deletion();
    assert_eq!(desk.connect(), []);
    assert!(desk.is_sure());
    assert_eq!(desk.kinds(), ["review", "discard_preview", "discard", "review", "discard_preview"]);
    // The answer of the first connection is no answer for the second one.
    let mut desk = approval();
    let old = desk.last().id;
    desk.connect();
    assert_eq!(desk.answers(old, Ok(Value::Null)), None);
}

// ---- Refusals ----

#[test]
fn a_refusal_stands_at_its_place() {
    let sent = || {
        let mut desk = Desk::opens("everything");
        desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
        desk.press(Press::Send);
        desk
    };
    // The question that it is about opens.
    let mut desk = sent();
    desk.refuses(RefusalCode::NeedsAnAnswer, Some(&row(2)));
    assert_eq!(desk.step(), at_question(QuestionId::Titles));
    assert_eq!(desk.problem(&row(2)).as_deref(), Some("Say what this video is."));
    assert_eq!(desk.notice(), None);
    // A title's key.
    let mut desk = sent();
    desk.refuses(RefusalCode::NotCopied, Some(&key(2)));
    let sentence = Some("This video was not copied, so it can't be chosen.");
    assert_eq!((desk.step(), desk.problem(&row(2)).as_deref()), (at_question(QuestionId::Titles), sentence));
    // A place that the page does not show, and none: the sentence stands above.
    for about in [Some("season"), Some("t09-00809 title"), Some(IDENTITY_ID), None] {
        let mut desk = sent();
        desk.refuses(RefusalCode::NotAChoice, about);
        assert_eq!((desk.step(), desk.notice().as_deref()), (Step::LookItOver, Some("This can't be chosen here.")));
        assert!(!desk.button(&Press::Send).is_off);
        assert_eq!(desk.kinds(), ["review", "review_action"]);
    }
    // Only a code without a sentence shows the engine's own.
    let mut desk = sent();
    let message = "This is the engine's own sentence.".to_string();
    let refused = Refused { message: message.clone(), code: None, about: None };
    desk.answers(desk.last().id, Err(refused));
    assert_eq!(desk.notice(), Some(message));
    // A folded track is folded open.
    let mut desk = Desk::opens("tracks");
    let folded = desk.asked().folded.unwrap().groups[0].field.clone();
    desk.to_the_end(&[]);
    desk.press(Press::Send);
    desk.refuses(RefusalCode::NotAChoice, Some(&folded));
    assert!(desk.asked().folded.unwrap().is_open && desk.problem(&folded).is_some());
    // A deletion that is refused leaves the question, with the sentence above it.
    let mut desk = Desk::opens("nothing-asked");
    desk.press(Press::Delete);
    desk.press(Press::Sure(true));
    desk.refuses(RefusalCode::StepRunning, None);
    assert!(desk.is_sure() && !desk.button(&Press::Sure(true)).is_off);
    assert!(desk.notice().unwrap().starts_with("lazymkv is working on this disc."));
    // A document that is refused can be asked for again, and a place that is not on the open question moves nothing.
    let mut desk = Desk::opens("everything");
    desk.told(changes);
    desk.refuses(RefusalCode::TmdbSilent, Some(IDENTITY_ID));
    let notice = desk.page().notice.unwrap();
    assert_eq!((notice.text.as_str(), notice.again), ("TMDb did not answer. Please try again in a moment.", true));
    assert_eq!(desk.step(), at_question(QuestionId::Folder));
    desk.press(Press::Again);
    assert_eq!((desk.kinds().len(), desk.notice()), (3, None));
}

/// The size is not known, or the engine did not say it.
#[test]
fn a_preview_that_nobody_can_read_names_no_size() {
    for odd in [Ok(json!({"unknown": "a sentence"})), Ok(json!(7)), Err(refused(RefusalCode::NoJob, None))] {
        let mut desk = Desk::opens("nothing-asked");
        desk.press(Press::Delete);
        assert_eq!(desk.answers(desk.last().id, odd), Some(vec![]));
        let sure = desk.sure();
        assert!(!sure.waits && !sure.said.iter().any(|said| said.contains("frees")), "{sure:?}");
    }
}

// ---- An engine that is newer, or odd ----

const UNKNOWN: &str = "This disc has a question that this app does not know. Restart lazymkv.";

#[test]
fn a_document_that_nobody_can_read_is_told_of() {
    let mut newer = json!(document("everything"));
    newer["format"] = json!(99);
    let other = json!(disc("everything", "job-2"));
    for odd in [Value::Null, json!({"a": 1}), newer, other] {
        let mut desk = Desk::with(&[document("everything")]);
        desk.open(&document("everything"));
        desk.ok(odd.clone());
        assert_eq!((desk.notice().as_deref(), desk.page().body), (Some(UNKNOWN), Body::Wait));
        // An open page keeps what it has.
        let mut desk = answered_two();
        let before = kept(&desk);
        desk.told(changes);
        desk.ok(odd);
        assert_eq!((desk.notice().as_deref(), kept(&desk)), (Some(UNKNOWN), before));
    }
}

/// The engine's news of the job asks for that document again, and at last asks no more. What the page said stays.
#[test]
fn news_does_not_take_the_place_of_an_unknown_document() {
    let mut desk = Desk::with(&[document("everything")]);
    desk.open(&document("everything"));
    desk.ok(Value::Null);
    for round in 0..6 {
        let count = desk.kinds().len();
        desk.told(|job| job.title = Some(format!("Kettles {round}")));
        if desk.kinds().len() > count {
            desk.ok(Value::Null);
        }
        let notice = desk.page().notice.expect("a sentence");
        assert_eq!((notice.text.as_str(), notice.again), (UNKNOWN, false), "{round}");
    }
    assert_eq!(desk.kinds().len(), 4, "three times without a press");
}

#[test]
fn an_answer_that_the_page_does_not_show_is_not_taken() {
    // The engine proposes a word for the track that this app has no words for.
    let track = format!("{} sub 3", key(1));
    let mut doc = document("everything");
    let item = doc.titles[0].items.iter_mut().find(|item| item.id == track).unwrap();
    item.answers.push("karaoke".to_string());
    item.stands = "karaoke".to_string();
    let mut desk = Desk::of(doc.clone());
    desk.jump(&QuestionId::Subtitles(key(1)));
    assert!(chosen(&desk.group(&track)).is_empty());
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Subtitles(key(1))));
    assert!(desk.problem(&track).is_some());
    assert_eq!(desk.given(&track), None);
    // Nor on the way to the end.
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!(desk.step(), at_question(QuestionId::Subtitles(key(1))));
    desk.press(Press::Back);
    desk.press(Press::Open(Step::LookItOver));
    assert_eq!(desk.step(), at_question(QuestionId::Subtitles(key(1))));
    desk.choose(&track, "regular");
    desk.next();
    assert_ne!(desk.step(), at_question(QuestionId::Subtitles(key(1))));

    // No answer of the question is known here.
    doc.titles[0].items.iter_mut().find(|item| item.id == track).unwrap().answers = vec!["karaoke".to_string()];
    let mut desk = Desk::of(doc);
    desk.jump(&QuestionId::Subtitles(key(1)));
    assert_eq!(desk.notice().as_deref(), Some(UNKNOWN));
    desk.next();
    assert_eq!(desk.step(), at_question(QuestionId::Subtitles(key(1))));
    assert_eq!((desk.notice().as_deref(), desk.kinds()), (Some(UNKNOWN), vec!["review"]));
}

/// Whatever an engine answers, however often, the page asks only a few times by itself.
#[test]
fn no_answer_makes_the_page_ask_without_end() {
    let silent = |mut doc: ReviewDoc| {
        doc.built_for = None;
        doc
    };
    let mut answers: Vec<Result<Value, Refused>> = vec![Ok(Value::Null), Ok(json!({})), Ok(json!([1]))];
    answers.extend(FILES.iter().map(|(name, _)| Ok(json!(document(name)))));
    answers.extend(FILES.iter().map(|(name, _)| Ok(json!(silent(document(name))))));
    answers.push(Ok(json!(made_for(document("unknown"), TmdbKind::Movie, 900_777))));
    answers.extend(RefusalCode::ALL.iter().map(|code| Err(refused(*code, Some(IDENTITY_ID)))));
    answers.extend(RefusalCode::ALL.iter().map(|code| Err(refused(*code, None))));
    answers.push(Err(Refused { message: "no".into(), code: None, about: None }));
    let begin: [fn(&mut Desk); 5] = [
        |_| {},
        |desk| {
            desk.choose(IDENTITY_ID, "movie 900004");
            desk.next();
        },
        |desk| {
            desk.types(SEARCH, "Kettles");
            desk.press(Press::Search);
        },
        |desk| {
            desk.press(Press::Delete);
        },
        |desk| {
            desk.press(Press::Delete);
            desk.press(Press::Sure(true));
        },
    ];
    // The engine tells of the job each time, or the connection goes each time, or neither.
    for news in 0..3 {
        for begin in begin {
            for answer in &answers {
                let mut desk = Desk::opens("unknown");
                begin(&mut desk);
                desk.told(changes);
                let mut answered = 0;
                for round in 0..60u64 {
                    if desk.reviews.page(&Link::Live, &SampleClock).is_none() {
                        break;
                    }
                    let open: Vec<u64> = desk.sent[answered..].iter().map(|sent| sent.id).collect();
                    answered = desk.sent.len();
                    for id in open {
                        if news == 1 {
                            desk.told(|job| job.title = Some(format!("Kettles {round}")));
                        }
                        desk.answers(id, answer.clone());
                    }
                    if news == 2 {
                        desk.lose();
                        desk.connect();
                    }
                    desk.wait(4);
                }
                let sent = desk.kinds();
                assert!(sent.len() <= 14, "{news}, {answer:?}: {sent:?}");
                let once = |kind: &str| sent.iter().filter(|each| **each == kind).count() <= 1;
                assert!(once("discard") && once("review_action"), "{sent:?}");
            }
        }
    }
}
