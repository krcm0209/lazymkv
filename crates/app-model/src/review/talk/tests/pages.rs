//! Which page a press or a text was made on (RP-E1, RP-E2): one that was made on an old page comes when another one is
//! shown.

use super::*;

fn collision(number: u32) -> Step {
    at_question(QuestionId::Collision(key(number)))
}

/// Two files are in the way, and both have the answer "replace", of which nobody was asked yet whether they are sure.
fn both_replaced() -> Desk {
    let mut desk = Desk::of(two_files());
    let clicks = [(FOLDER_ID, "new"), (&*file(1), "keep_both"), (&*file(2), "keep_both"), (DAMAGE_ID, "use")];
    desk.to_the_end(&clicks);
    desk.press(Press::Open(collision(2)));
    desk.choose(&file(2), "replace");
    desk.press(Press::Back);
    desk.choose(&file(1), "replace");
    assert!(!desk.is_sure());
    desk
}

fn is_about(desk: &Desk, name: &str) -> bool {
    desk.sure().said.iter().any(|said| said.starts_with("The file is") && said.contains(name))
}

#[test]
fn a_second_press_is_no_yes_to_the_next_file() {
    let mut desk = both_replaced();
    desk.next();
    let first = desk.page();
    assert!(is_about(&desk, "2160p\""));
    desk.press(Press::Sure(true));
    let second = desk.page();
    // The heading and the buttons are the same, and the file is another one.
    assert_eq!((&second.sign, &second.buttons), (&first.sign, &first.buttons));
    assert!(is_about(&desk, "Extended Cut\""));
    assert_ne!(second.number, first.number);
    assert_eq!(desk.press_on(first.number, Press::Sure(true)), []);
    assert_eq!(desk.page(), second);
    assert_eq!(desk.press_on(first.number, Press::Sure(false)), []);
    assert_eq!(desk.page(), second);
    // A press of this page is one.
    desk.press(Press::Sure(true));
    assert!(!desk.is_sure());
    desk.press(Press::Open(Step::LookItOver));
    desk.press(Press::Send);
    desk.comes(&two_files());
    let collisions = desk.last().payload["overrides"]["collision"].as_array().unwrap().clone();
    assert_eq!(collisions.iter().filter(|answer| answer["action"] == json!("replace")).count(), 2);
}

#[test]
fn a_second_press_is_no_yes_to_a_deletion() {
    let mut desk = Desk::opens("everything");
    let page = desk.number();
    desk.press(Press::Delete);
    let asks = desk.page();
    assert!(desk.is_sure());
    for press in [Press::Delete, Press::Sure(true), Press::Sure(false), Press::Next] {
        assert_eq!(desk.press_on(page, press), []);
        assert_eq!((desk.page(), desk.kinds()), (asks.clone(), vec!["review", "discard_preview"]));
    }
    desk.press(Press::Sure(true));
    assert_eq!(desk.last().kind, "discard");
}

#[test]
fn a_second_press_sends_nothing() {
    let mut desk = Desk::opens("everything");
    let at_the_damage = |desk: &Desk| desk.step() == at_question(QuestionId::Damage);
    for (field, word) in [(FOLDER_ID, "new"), (&*file(1), "keep_both"), (DAMAGE_ID, "use")] {
        while !groups(&desk.asked()).any(|group| group.field == field) {
            desk.next();
        }
        desk.choose(field, word);
        if !at_the_damage(&desk) {
            desk.next();
        }
    }
    let page = desk.number();
    desk.next();
    let last = desk.page();
    assert_eq!(desk.step(), Step::LookItOver);
    for press in [Press::Next, Press::Send, Press::Delete, Press::Open(Step::LookItOver)] {
        assert_eq!(desk.press_on(page, press), []);
        assert_eq!((desk.page(), desk.kinds()), (last.clone(), vec!["review"]));
    }
    desk.press(Press::Send);
    assert_eq!(desk.last().kind, "review_action");
}

#[test]
fn each_page_has_its_own_number() {
    let (first, second) = (document("everything"), disc("tracks", "job-2"));
    let mut desk = Desk::with(&[first.clone(), second.clone()]);
    let mut seen = BTreeSet::new();
    let mut is_new = |desk: &Desk| seen.insert(desk.number());
    desk.open(&first);
    assert!(is_new(&desk), "it waits for its document");
    desk.comes(&first);
    assert!(is_new(&desk), "the first question");
    desk.choose(FOLDER_ID, "new");
    assert!(!is_new(&desk), "an answer is no other page");
    desk.next();
    assert!(is_new(&desk), "the next question");
    desk.choose(&row(2), "cut");
    desk.types(&row(2), "Ext");
    assert!(!is_new(&desk), "nor is a text");
    desk.press(Press::Back);
    assert!(is_new(&desk), "the first question again");
    desk.press(Press::Delete);
    assert!(is_new(&desk), "the second question");
    desk.ok(preview(5));
    assert!(!is_new(&desk), "with its size");
    desk.press(Press::Sure(false));
    assert!(is_new(&desk), "without it");
    // Another disc, and back.
    desk.open(&second);
    assert!(is_new(&desk), "another disc");
    desk.comes(&second);
    assert!(is_new(&desk), "with its document");
    desk.open(&first);
    assert!(!is_new(&desk), "the page as it was");
    // A document that is the same, and one that is not.
    desk.told(|job| job.review_reasons.clear());
    desk.comes(&a_moment_later(&first));
    assert!(!is_new(&desk), "the same document");
    desk.told(|job| job.title = Some("Kettles".to_string()));
    let mut other = first.clone();
    other.titles[0].seconds = Some(7_921);
    desk.comes(&other);
    assert!(is_new(&desk), "another document");
}

/// What goes on and what answers counts only on the page that is shown. The rest counts at its place, also when a
/// document has come since then.
#[test]
fn an_old_page_goes_nowhere() {
    let mut desk = Desk::opens("versions");
    desk.choose(&row(2), "cut");
    let page = desk.number();
    // It is on its way when somebody types.
    desk.told(|job| job.title = Some("Kettles".to_string()));
    desk.choose(&row(3), "not_wanted");
    assert_eq!(desk.kinds(), ["review", "review"]);
    let mut other = document("versions");
    other.titles[0].seconds = Some(7_921);
    desk.comes(&other);
    assert_ne!(desk.number(), page);
    desk.types_on(page, &row(2), "Harbour Cut");
    assert_eq!(desk.group(&row(2)).text.unwrap().text, "Harbour Cut");
    let now = desk.page();
    assert_eq!(desk.press_on(page, Press::Next), []);
    assert_eq!(desk.page(), now);
    let answer = Press::Choose { field: row(3), word: "cut".into() };
    assert_eq!(desk.press_on(page, answer.clone()), []);
    assert_eq!(desk.page(), now);

    // The page is at another question. What was pressed at the one before is no answer to it.
    let page = desk.number();
    desk.next();
    assert_eq!(desk.step(), Step::LookItOver);
    let now = desk.page();
    for press in [answer, Press::Back, Press::Play { field: row(1), video: key(1) }, Press::Fold] {
        assert_eq!(desk.press_on(page, press), []);
        assert_eq!(desk.page(), now);
    }
    // Whoever leaves, leaves the disc, wherever its page was.
    assert_eq!(desk.press_on(page, Press::Later), [Wants::Leave(None)]);
}

/// The word of a folder is its place in the document's list, and another document can have another folder there
/// (RP-E2).
#[test]
fn an_answer_is_to_the_list_that_was_shown() {
    let mut desk = Desk::opens("folders");
    let page = desk.number();
    let names = |desk: &Desk| -> Vec<String> {
        desk.group(FOLDER_ID).answers.into_iter().map(|answer| answer.head).collect()
    };
    let before = names(&desk);
    let mut doc = document("folders");
    doc.folder.as_mut().unwrap().found.reverse();
    desk.told(|job| job.title = Some("Kettles".to_string()));
    desk.comes(&doc);
    assert_eq!(desk.step(), at_question(QuestionId::Folder));
    assert_ne!(names(&desk), before);
    let first = Press::Choose { field: FOLDER_ID.into(), word: "1".into() };
    desk.press_on(page, first.clone());
    assert_eq!(desk.given(FOLDER_ID), None);
    desk.press(first);
    assert_eq!(desk.given(FOLDER_ID), Some(("1", By::User)));
}

#[test]
fn a_text_never_goes_to_another_disc() {
    let (first, second) = (document("unknown"), disc("unknown", "job-2"));
    let mut desk = Desk::with(&[first.clone(), second.clone()]);
    desk.open(&first);
    desk.comes(&first);
    let page = desk.number();
    desk.open(&second);
    desk.comes(&second);
    let now = desk.page();
    desk.types_on(page, SEARCH, "Kettles");
    let answer = Press::Choose { field: IDENTITY_ID.into(), word: "movie 900001".into() };
    for press in [answer, Press::Search, Press::Next, Press::Later] {
        assert_eq!(desk.press_on(page, press), []);
        assert_eq!((desk.page(), desk.kinds()), (now.clone(), vec!["review", "review"]));
    }
    desk.open(&first);
    assert_eq!(desk.asked().search.unwrap().text, "");
    // A conversation that begins anew has no page of the one before it.
    desk.told(|job| job.answered = true);
    desk.told(|job| job.answered = false);
    desk.open(&first);
    desk.comes(&first);
    desk.types_on(page, SEARCH, "Kettles");
    assert_eq!(desk.asked().search.unwrap().text, "");
}

#[test]
fn the_page_knows_what_it_offers() {
    let mut offered = 0;
    let everything: Vec<Press> = {
        let pages = FILES.iter().filter(|(name, _)| *name != "a-show").map(|(name, _)| Desk::opens(name).page());
        let more = [Press::Back, Press::Next, Press::Send, Press::Sure(true), Press::Sure(false), Press::Again];
        pages.flat_map(|page| presses(&page)).chain(more).chain([Press::ToFolders, Press::Fold]).collect()
    };
    let mut hold = |page: &ReviewPage| {
        let here = presses(page);
        for press in &everything {
            assert_eq!(page.offers(press), here.contains(press), "{press:?}: {page:?}");
        }
        assert!(here.iter().all(|press| page.offers(press)));
        offered += here.len();
    };
    for (name, _) in FILES.iter().filter(|(name, _)| *name != "a-show") {
        for question in Flow::new(document(name)).questions() {
            let mut desk = Desk::opens(name);
            desk.jump(&question.id);
            hold(&desk.page());
            desk.press(Press::Fold);
            hold(&desk.page());
        }
        // Every question was open once, as on each way to the last page.
        let mut desk = Desk::opens(name);
        if let Some(last) = Flow::new(document(name)).questions().last() {
            desk.jump(&last.id);
        }
        desk.stands(Step::LookItOver);
        hold(&desk.page());
        desk.press(Press::Delete);
        hold(&desk.page());
        desk.press(Press::Sure(true));
        hold(&desk.page());
        desk.lose();
        hold(&desk.page());
    }
    // Before the document, without one, and without a connection.
    let mut desk = Desk::with(&[document("unknown")]);
    desk.open(&document("unknown"));
    hold(&desk.page());
    desk.refuses(RefusalCode::NotSaved, None);
    assert!(desk.page().offers(&Press::Again));
    hold(&desk.page());
    let mut desk = Desk::opens("unknown");
    assert!(desk.page().offers(&Press::Search) && desk.page().offers(&Press::Next));
    desk.lose();
    assert!(!desk.page().offers(&Press::Search) && !desk.page().offers(&Press::Next));
    hold(&desk.page());
    // The button waits for the document, and a question that was not reached yet can't be opened.
    let mut desk = Desk::opens("everything");
    assert!(!desk.page().offers(&Press::Open(at_question(QuestionId::Damage))));
    desk.told(|job| job.title = Some("Kettles".to_string()));
    assert!(!desk.page().offers(&Press::Next) && desk.page().offers(&Press::Later));
    hold(&desk.page());
    // The answers are on their way. The rows of the last page still stand there, and lead nowhere.
    let mut desk = Desk::opens("everything");
    desk.to_the_end(&[(FOLDER_ID, "new"), (&file(1), "keep_both"), (DAMAGE_ID, "use")]);
    desk.press(Press::Send);
    let sending = desk.page();
    assert!(desk.end().blocks.iter().flat_map(|block| &block.rows).any(|row| row.change.is_some()));
    for press in presses(&sending).iter().chain(&everything) {
        assert_eq!(sending.offers(press), [Press::Later, Press::ToStatus].contains(press), "{press:?}");
    }
    assert!(offered > 300, "{offered}");
}
