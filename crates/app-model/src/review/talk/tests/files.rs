//! A file in the way that is another one by the time the answers go out (RP-E47). The job's line does not tell of it,
//! and neither does the document's stamp, which holds only where the file is.

use lazymkv_core::review::ReviewReason;

use super::*;

const THANKS: &str = "Thank you. lazymkv goes on with Seven Quiet Kettles.";

fn collision() -> Step {
    at_question(QuestionId::Collision(key(1)))
}

/// `doc` with another file where the old one was. All else is the same.
fn with_another_file(doc: &ReviewDoc) -> ReviewDoc {
    let mut doc = doc.clone();
    doc.titles[0].items.iter_mut().find(|item| item.id == file(1)).unwrap().file.as_mut().unwrap().bytes += 1;
    doc
}

/// "The new one" and "Replace it", up to the last page.
fn agrees(desk: &mut Desk) {
    assert_eq!(desk.step(), collision());
    desk.choose(&file(1), "replace");
    desk.next();
    assert_eq!(desk.sure().question, "Replace the file that is there?");
    assert_eq!(desk.press(Press::Sure(true)), []);
    assert_eq!((desk.step(), desk.is_sure()), (Step::LookItOver, false));
}

/// The last page, with a yes to the file that the sample `file-there` has in the way.
fn agreed() -> Desk {
    let mut desk = Desk::opens("file-there");
    agrees(&mut desk);
    assert_eq!(desk.kinds(), ["review"]);
    desk
}

/// The same after the button that sends.
fn pressed() -> Desk {
    let mut desk = agreed();
    assert_eq!(desk.press(Press::Send), []);
    assert_eq!(desk.kinds(), ["review", "review"], "it asks which file is there now");
    desk
}

/// Nothing that changes something went out, and the yes counts for no file any more.
fn asks_again(desk: &Desk) {
    assert_eq!((desk.step(), desk.is_sure(), desk.given(&file(1))), (collision(), false, None));
    assert!(desk.talk().agreed.is_empty());
}

fn is_on_its_way(desk: &Desk) -> bool {
    let send = desk.button(&Press::Send);
    send.waits && send.is_off
}

#[test]
fn a_yes_goes_out_for_the_same_file() {
    let doc = document("file-there");
    let mut desk = pressed();
    assert_eq!(desk.last().request, Request::Review { job: JOB.into(), all: false, with: ReviewWith::default() });
    // The button says so, and does nothing more.
    assert!(is_on_its_way(&desk));
    assert_eq!((desk.press(Press::Send), desk.kinds().len()), (vec![], 2));
    assert_eq!(desk.comes(&a_moment_later(&doc)), []);
    assert_eq!(desk.kinds(), ["review", "review", "review_action"]);
    assert_eq!(desk.last().payload["overrides"]["collision"][0]["action"], json!("replace"));
    assert_eq!(desk.last().payload["stamp"], json!("another"));
    assert!(is_on_its_way(&desk) && desk.notice().is_none());
    desk.press(Press::Send);
    desk.wait(20);
    assert_eq!(desk.kinds().len(), 3);
    assert_eq!(desk.ok(Value::Null), left(THANKS));

    // "Replace it" at the question that the button opened is the same.
    let mut desk = agreed();
    desk.talk_mut().agreed.clear();
    desk.press(Press::Send);
    assert!(desk.is_sure() && desk.kinds().len() == 1);
    desk.press(Press::Sure(true));
    assert_eq!((desk.kinds(), desk.step(), desk.is_sure()), (vec!["review", "review"], Step::LookItOver, false));
    desk.comes(&doc);
    assert_eq!(desk.kinds(), ["review", "review", "review_action"]);

    // And so is a press while the document in hand is an old one: it asks for one, and not for two.
    let mut desk = agreed();
    desk.told(|job| job.review_reasons.push(ReviewReason::ReadErrors));
    desk.refuses(RefusalCode::NotSaved, None);
    desk.press(Press::Send);
    assert_eq!(desk.kinds(), ["review"; 3]);
    desk.comes(&doc);
    assert_eq!(desk.kinds(), ["review", "review", "review", "review_action"]);
}

/// Without a file to replace the answers go out at once, and a document that a press waited for sends nothing.
#[test]
fn other_answers_wait_for_no_file() {
    let doc = document("file-there");
    let both_stay = || {
        let mut desk = Desk::opens("file-there");
        desk.choose(&file(1), "keep_both");
        desk.next();
        desk
    };
    let mut desk = both_stay();
    desk.press(Press::Send);
    assert_eq!(desk.kinds(), ["review", "review_action"]);
    let mut desk = both_stay();
    desk.told(|job| job.review_reasons.push(ReviewReason::ReadErrors));
    desk.refuses(RefusalCode::NotSaved, None);
    desk.press(Press::Send);
    desk.comes(&doc);
    assert_eq!((desk.kinds(), desk.step()), (vec!["review"; 3], Step::LookItOver));
    desk.press(Press::Send);
    assert_eq!(desk.last().kind, "review_action");
}

#[test]
fn a_yes_is_none_for_another_file() {
    let other = with_another_file(&document("file-there"));
    let mut desk = pressed();
    assert_eq!(desk.comes(&other), []);
    asks_again(&desk);
    assert_eq!(desk.kinds(), ["review", "review"]);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. 1 question is new."));
    // The new file needs a yes of its own, which counts for that one.
    desk.next();
    assert!(desk.problem(&file(1)).is_some());
    agrees(&mut desk);
    desk.press(Press::Send);
    desk.comes(&other);
    assert_eq!(desk.kinds(), ["review", "review", "review", "review_action"]);

    // Something else is another one: the last page says so, and is looked over again.
    let mut desk = pressed();
    let mut longer = document("file-there");
    longer.titles[0].seconds = Some(7_921);
    desk.comes(&longer);
    assert_eq!((desk.kinds().len(), desk.step()), (2, Step::LookItOver));
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. Your answers still fit."));
    desk.press(Press::Send);
    desk.comes(&longer);
    assert_eq!(desk.kinds(), ["review", "review", "review", "review_action"]);
}

/// The last page can open before "The new one" has its yes, which the button that sends then asks for. If that press
/// waited for a document and another one came, the last page has not shown what would go out (RP-E48).
#[test]
fn a_yes_after_another_document_leads_to_the_last_page() {
    let doc = document("file-there");
    let mut longer = doc.clone();
    longer.titles[0].seconds = Some(7_921);
    for (came, is_another) in [(&longer, true), (&doc, false)] {
        let mut desk = Desk::of(movie_and_file());
        assert_eq!(desk.step(), at_question(QuestionId::Titles));
        desk.choose(&row(1), "feature");
        desk.next();
        assert_eq!(desk.step(), collision());
        desk.choose(&file(1), "replace");
        desk.press(Press::Back);
        // The question that is open is gone.
        desk.told(|job| job.review_reasons.push(ReviewReason::ReadErrors));
        desk.comes(&doc);
        assert_eq!((desk.step(), desk.given(&file(1)).unwrap().0), (Step::LookItOver, "replace"));
        assert!(desk.talk().agreed.is_empty());
        // The document in hand is an old one, so the press asks for one.
        desk.told(|job| job.title = Some("Kettles".to_string()));
        desk.refuses(RefusalCode::NotSaved, None);
        desk.press(Press::Send);
        assert_eq!(desk.kinds(), ["review"; 4]);
        desk.comes(came);
        assert_eq!(desk.sure().question, "Replace the file that is there?");

        desk.press(Press::Sure(true));
        assert_eq!((desk.step(), desk.is_sure()), (Step::LookItOver, false));
        if is_another {
            assert_eq!(desk.kinds(), ["review"; 4], "nobody saw what goes out");
            desk.press(Press::Send);
        }
        // Then the last look, which sends them.
        desk.comes(came);
        assert_eq!(desk.last().kind, "review_action");
        assert_eq!(desk.last().payload["overrides"]["collision"][0]["action"], json!("replace"));
    }
}

/// Two discs hold the same movie, and one old file is in the way of both. After the first was filed its file is there.
#[test]
fn the_file_of_another_disc_is_not_replaced() {
    let (second, first) = (document("file-there"), disc("file-there", "job-2"));
    let mut desk = Desk::with(&[second.clone(), first.clone()]);
    desk.open(&second);
    desk.comes(&second);
    agrees(&mut desk);
    desk.press(Press::Later);
    desk.open(&first);
    desk.comes(&first);
    agrees(&mut desk);
    desk.press(Press::Send);
    desk.comes(&first);
    assert_eq!(desk.last().kind, "review_action");
    desk.ok(Value::Null);
    // Nobody told of the second disc, so its line is the same as before.
    let count = desk.kinds().len();
    desk.open(&second);
    assert_eq!((desk.kinds().len(), desk.last().kind), (count + 1, "review"));
    desk.comes(&with_another_file(&second));
    asks_again(&desk);
    assert_eq!(desk.notice().as_deref(), Some("Something changed on this disc. 1 question is new."));
    assert_eq!(desk.kinds().iter().filter(|kind| **kind == "review_action").count(), 1);
}

/// The page can have been away for long, so it does not show an old file as the one that is there.
#[test]
fn a_page_with_a_file_in_the_way_opens_with_a_new_document() {
    for (name, asks) in [("file-there", 1), ("everything", 1), ("tracks", 0), ("versions", 0)] {
        let doc = document(name);
        let mut desk = Desk::of(doc.clone());
        let before = desk.page();
        desk.press(Press::Later);
        desk.open(&doc);
        assert_eq!(desk.kinds().len(), 1 + asks, "{name}");
        if asks == 1 {
            assert!(desk.button(&Press::Next).waits, "{name}");
            desk.comes(&a_moment_later(&doc));
        }
        assert_eq!(desk.page(), before, "{name}");
    }
    // Not while the answers are on their way, nor without a connection.
    let mut desk = Desk::opens("everything");
    desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
    desk.press(Press::Send);
    desk.press(Press::Later);
    desk.open(&document("everything"));
    assert_eq!(desk.kinds(), ["review", "review_action"]);
    let mut desk = Desk::opens("everything");
    desk.press(Press::Later);
    desk.lose();
    desk.open(&document("everything"));
    assert_eq!(desk.kinds(), ["review"]);
}

/// Whoever did something else meanwhile, or lost the engine, did not press for what comes now.
#[test]
fn nothing_goes_out_for_a_press_that_is_over() {
    let doc = document("file-there");
    // "Answer later". The page is as it was when it opens again, with its yes.
    let mut desk = pressed();
    desk.press(Press::Later);
    assert_eq!(desk.comes(&doc), []);
    assert_eq!(desk.kinds(), ["review", "review"]);
    desk.open(&doc);
    desk.comes(&doc);
    assert_eq!((desk.kinds(), desk.step()), (vec!["review"; 3], Step::LookItOver));
    // The same, and the document comes only then.
    let mut desk = pressed();
    desk.press(Press::Later);
    desk.open(&doc);
    desk.comes(&doc);
    assert_eq!((desk.kinds(), desk.step()), (vec!["review"; 3], Step::LookItOver));
    assert!(!desk.button(&Press::Send).is_off);
    // Back, and "Change".
    for press in [Press::Back, Press::Open(collision())] {
        let mut desk = pressed();
        desk.press(press);
        desk.comes(&doc);
        assert_eq!((desk.kinds(), desk.step()), (vec!["review"; 2], collision()));
    }
    // The connection is lost, and there is another one.
    let mut desk = pressed();
    desk.lose();
    desk.connect();
    desk.comes(&doc);
    desk.wait(20);
    assert_eq!((desk.kinds(), desk.step()), (vec!["review"; 3], Step::LookItOver));
    desk.press(Press::Send);
    desk.comes(&doc);
    assert_eq!(desk.last().kind, "review_action");
    // The disc was answered elsewhere.
    let mut desk = pressed();
    assert_eq!(desk.told(|job| job.answered = true), left("Seven Quiet Kettles needs no answer any more."));
    assert_eq!(desk.comes(&doc), []);
    assert_eq!(desk.kinds(), ["review", "review"]);
}

#[test]
fn a_refusal_is_told_of_before_anything_goes_out() {
    let doc = document("file-there");
    // Busy is asked once more, and that press is still the one.
    let mut desk = pressed();
    desk.refuses(RefusalCode::Busy, None);
    assert!(is_on_its_way(&desk));
    desk.wait(3);
    assert_eq!(desk.kinds(), ["review"; 3]);
    desk.comes(&doc);
    assert_eq!(desk.kinds(), ["review", "review", "review", "review_action"]);
    // Any other refusal is told of, and so is a document that nobody can read. Nothing goes out by itself.
    let mut desk = pressed();
    desk.refuses(RefusalCode::NotSaved, None);
    desk.wait(20);
    assert_eq!((desk.kinds().len(), desk.step(), is_on_its_way(&desk)), (2, Step::LookItOver, false));
    assert!(desk.page().notice.unwrap().again);
    // "Try again" goes on where it failed.
    desk.press(Press::Again);
    assert_eq!(desk.kinds(), ["review"; 3]);
    desk.comes(&doc);
    assert_eq!(desk.last().kind, "review_action");
    let mut desk = pressed();
    desk.ok(Value::Null);
    desk.wait(20);
    assert_eq!((desk.kinds().len(), desk.notice().is_some()), (2, true));

    // The answers come too late after all. The last page opens again, and the next press looks at the file once more.
    let mut desk = pressed();
    desk.comes(&doc);
    desk.refuses(RefusalCode::OutOfDate, None);
    desk.comes(&doc);
    assert_eq!((desk.kinds().len(), desk.step()), (4, Step::LookItOver));
    desk.press(Press::Send);
    assert_eq!(desk.last().kind, "review");
    desk.comes(&doc);
    assert_eq!(desk.kinds().iter().filter(|kind| **kind == "review_action").count(), 2);
}

/// The document did not come at the last page. Gives the number of an older page at the same place too.
fn failed() -> (Desk, u64) {
    let mut desk = agreed();
    let older = desk.number();
    desk.press(Press::Back);
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    assert_ne!(desk.number(), older);
    desk.press(Press::Send);
    desk.refuses(RefusalCode::NotSaved, None);
    (desk, older)
}

/// "Try again" can send what the last page shows, so it counts only on the page that is shown.
#[test]
fn try_again_counts_only_on_the_page_that_is_shown() {
    let (mut desk, older) = failed();
    let count = desk.kinds().len();
    assert_eq!((desk.press_on(older, Press::Again), desk.kinds().len()), (vec![], count));
    desk.press(Press::Again);
    desk.comes(&document("file-there"));
    assert_eq!((desk.kinds().len(), desk.last().kind), (count + 2, "review_action"));
}

/// Back was pressed on the older page, so nobody has read the notice, and it still stands there. "Try again" asks for
/// the document, and sends nothing from another page than the last one.
#[test]
fn try_again_sends_nothing_from_a_question() {
    let (mut desk, older) = failed();
    desk.press_on(older, Press::Back);
    assert_eq!(desk.step(), collision());
    assert!(desk.page().offers(&Press::Again));
    desk.press(Press::Again);
    desk.comes(&document("file-there"));
    assert_eq!((desk.step(), desk.last().kind), (collision(), "review"));
}
