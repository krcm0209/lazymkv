//! Conversations that go at random, each from a seed of its own so that it can be gone through again: presses, texts,
//! answers of an engine that is at times slow, busy, newer or odd, news of the job, and connections that are lost. What
//! has to hold is held after each step.

use lazymkv_core::job::State;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::ItemKind;

use super::*;

/// How many conversations each sample has, and how many steps each of them.
const RUNS: u64 = 12;
const STEPS: usize = 90;

/// Numbers that look like chance and are the same in each run of the tests (SplitMix64).
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() % end as u64) as usize
    }

    fn one_in(&mut self, many: usize) -> bool {
        self.below(many) == 0
    }

    fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

/// How often what has to be held did happen, so that nobody holds it of nothing.
#[derive(Clone, Copy, Debug, Default)]
struct Tally {
    answers: usize,
    replacements: usize,
    deletions: usize,
    /// An answer of the user did not fit a new document.
    lost: usize,
    ends: usize,
}

/// What the user has said yes to, as somebody sees it who watches the window.
#[derive(Default)]
struct Watched {
    tally: Tally,
    /// The files whose replacing was agreed to, by field, for as long as the answer stands.
    replaced: BTreeSet<String>,
    sent: usize,
    steps: Vec<String>,
}

struct Before {
    page: Option<ReviewPage>,
    given: BTreeMap<String, String>,
    typed: BTreeMap<String, String>,
    asks_about: Option<String>,
}

/// The user's own answers, by field.
fn users(desk: &Desk) -> BTreeMap<String, String> {
    let Some(flow) = desk.reviews.talks.get(JOB).and_then(|talk| talk.flow.as_ref()) else { return BTreeMap::new() };
    let items = flow.doc().titles.iter().flat_map(|title| &title.items).map(|item| item.id.as_str());
    let fields = items.chain([IDENTITY_ID, FOLDER_ID, COPIED_ID, WHOLE_ID, DAMAGE_ID]);
    let given = fields.filter_map(|field| Some((field, flow.given(field)?)));
    given.filter(|(_, given)| given.by == By::User).map(|(id, given)| (id.to_string(), given.word.clone())).collect()
}

fn before(desk: &Desk) -> Before {
    let talk = desk.reviews.talks.get(JOB);
    let asks_about = talk.and_then(|talk| match &talk.sure.as_ref()?.what {
        What::Replace(field) => Some(field.clone()),
        What::Delete { .. } => None,
    });
    let typed = talk.map(|talk| talk.typed.clone()).unwrap_or_default();
    Before { page: desk.reviews.page(&desk.link, &SampleClock), given: users(desk), typed, asks_about }
}

impl Watched {
    /// Holds what a step did against what was there before it. `did` is what the user did, if it was the user.
    fn look(&mut self, desk: &Desk, before: Before, did: Option<&Press>) {
        let steps = &self.steps;
        let is_on = |press: &Press| {
            let mut buttons = before.page.iter().flat_map(|page| &page.buttons);
            buttons.any(|button| button.press == *press && !button.is_off)
        };
        let agreed = did == Some(&Press::Sure(true)) && is_on(&Press::Sure(true));
        let sure = before.page.as_ref().and_then(|page| match &page.body {
            Body::Sure(sure) => Some(sure.yes),
            _ => None,
        });
        if agreed && sure == Some("Replace it") {
            self.replaced.insert(before.asks_about.clone().expect("it is about a file"));
        }
        let sent: Vec<&Sent> = desk.sent[self.sent..].iter().collect();
        self.sent = desk.sent.len();
        let final_ones: Vec<&&Sent> =
            sent.iter().filter(|sent| ["review_action", "discard"].contains(&sent.kind)).collect();
        assert!(final_ones.len() <= 1, "{steps:?}");
        for sent in final_ones {
            // It is a press that sends it, on a button that is there.
            if sent.kind == "discard" {
                assert!(agreed && sure == Some("Delete"), "a deletion without a yes: {steps:?}");
                self.tally.deletions += 1;
                continue;
            }
            assert!(agreed || (did == Some(&Press::Send) && is_on(&Press::Send)), "sent by itself: {steps:?}");
            self.tally.answers += 1;
            let collisions = sent.payload["overrides"]["collision"].as_array().cloned().unwrap_or_default();
            for answer in collisions.iter().filter(|answer| answer["action"] == json!("replace")) {
                let items = desk.flow().doc().titles.iter().flat_map(|title| &title.items);
                let mut files = items.filter(|item| item.kind == ItemKind::Collision);
                let of_it = files.find(|item| item.path.as_deref() == answer["path"].as_str()).expect("a file");
                assert!(self.replaced.contains(&of_it.id), "a file without a yes: {steps:?}");
                self.tally.replacements += 1;
            }
        }

        let Some(talk) = desk.reviews.talks.get(JOB) else {
            self.replaced.clear();
            self.tally.ends += usize::from(before.page.is_some());
            return;
        };
        let given = users(desk);
        self.replaced.retain(|field| given.get(field).is_some_and(|word| word == "replace"));
        // What was typed is there, or was taken.
        for (field, text) in before.typed.iter().filter(|(field, _)| *field != SEARCH) {
            let is_new = matches!(did, Some(Press::Choose { field: at, .. }) if at == field);
            let taken = given.get(field).is_some_and(|word| word.starts_with("cut"));
            assert!(is_new || taken || talk.typed.contains_key(field), "{text:?} at {field} is gone: {steps:?}");
        }
        // An answer goes with another one, with "Keep it" and "Go back", and with a document that says so.
        let is_an_answer = matches!(did, Some(Press::Choose { .. } | Press::Sure(false)));
        let typed_taken = before.typed.keys().any(|field| !talk.typed.contains_key(field));
        let lost: Vec<&String> = before.given.keys().filter(|field| !given.contains_key(*field)).collect();
        if !lost.is_empty() && !is_an_answer && !(did.is_some() && typed_taken) {
            assert!(did.is_none(), "{lost:?} is gone with {did:?}: {steps:?}");
            self.tally.lost += 1;
            let page = desk.reviews.page(&Link::Live, &SampleClock);
            let is_told = page.is_none_or(|page| page.notice.is_some());
            assert!(is_told, "{lost:?} is gone, and nobody says so: {steps:?}");
        }
    }
}

/// The document with something else on it.
fn changed(doc: &ReviewDoc, dice: &mut Dice) -> ReviewDoc {
    let mut doc = doc.clone();
    doc.stamp = Some(format!("stamp {}", dice.below(1_000)));
    for _ in 0..=dice.below(2) {
        let title = dice.below(doc.titles.len());
        match dice.below(9) {
            0 => doc.titles[title].missing_from_copy ^= true,
            1 => {
                let mut items = doc.titles.iter_mut().flat_map(|title| &mut title.items);
                if let Some(file) = items.find_map(|item| item.file.as_mut()) {
                    file.bytes += 1;
                }
            }
            2 if !doc.points.is_empty() => {
                let at = dice.below(doc.points.len());
                doc.points.remove(at);
            }
            3 => doc.points.extend(document("folders").points),
            4 => doc.folder = document("folders").folder,
            5 => {
                let mut items: Vec<_> = doc.titles.iter_mut().flat_map(|title| &mut title.items).collect();
                let item = dice.below(items.len());
                items[item].in_doubt ^= true;
            }
            6 => {
                let mut items: Vec<_> = doc.titles.iter_mut().flat_map(|title| &mut title.items).collect();
                let item = dice.below(items.len());
                items[item].answers.push("something_new".to_string());
                items[item].stands = "something_new".to_string();
            }
            7 => doc.titles[title].seconds = Some(600 + dice.below(9_000) as u32),
            _ => doc.not_ripped = dice.below(3) as u32,
        }
    }
    doc
}

/// What the engine answers to `sent`. `doc` is its present document of the job.
fn answer(sent: &Sent, doc: &mut ReviewDoc, dice: &mut Dice) -> Result<Value, Refused> {
    if dice.one_in(6) {
        let places = [None, Some(IDENTITY_ID), Some(FOLDER_ID), Some("t01-00801 title"), Some("t02-00802"), Some("x")];
        // Those that end the conversation come more seldom.
        let ends = [RefusalCode::AnsweredAlready, RefusalCode::NotWaiting, RefusalCode::NoJob];
        let code = *dice.pick(RefusalCode::ALL);
        let code = if ends.contains(&code) && !dice.one_in(4) { RefusalCode::OutOfDate } else { code };
        return Err(refused(code, *dice.pick(&places)));
    }
    if dice.one_in(20) {
        return Ok(dice.pick(&[Value::Null, json!(7), json!({"results": [{}]}), json!({"bytes": "many"})]).clone());
    }
    match &sent.request {
        Request::Review { with, .. } => {
            if dice.one_in(4) {
                *doc = changed(doc, dice);
            }
            match with.identity {
                // A show leads to the text window, which ends the conversation.
                Some(TmdbIdentity { kind, id }) if kind == TmdbKind::Movie || dice.one_in(3) => {
                    Ok(json!(made_for(doc.clone(), kind, id)))
                }
                _ => Ok(json!(doc)),
            }
        }
        Request::IdentitySearch { .. } => {
            let list = [found(900_007, "Kettles, Again"), found(900_001, KETTLES)];
            Ok(results(&list[dice.below(3)..]))
        }
        Request::DiscardPreview { .. } => Ok(preview(5_000_000_000)),
        _ => Ok(Value::Null),
    }
}

fn converse(name: &str, seed: u64) -> Tally {
    let mut dice = Dice(seed);
    let mut doc = document(name);
    let mut desk = Desk::with(std::slice::from_ref(&doc));
    desk.open(&doc);
    let mut watched = Watched { steps: vec![format!("{name}, seed {seed}")], ..Watched::default() };
    let mut open: Vec<u64> = desk.sent.iter().map(|sent| sent.id).collect();
    let texts = ["", " ", "Extended Cut", "Final", "https://www.themoviedb.org/movie/900005", "Kettles"];
    for _ in 0..STEPS {
        let before = before(&desk);
        let count = desk.sent.len();
        let live = desk.link == Link::Live;
        let mut did = None;
        let step = match dice.below(20) {
            // The engine answers one of the requests, not always the first.
            0..=5 if live && !open.is_empty() => {
                let id = open.remove(dice.below(open.len()));
                let sent = desk.sent.iter().find(|sent| sent.id == id).unwrap().clone();
                let answer = answer(&sent, &mut doc, &mut dice);
                let step = format!("{} is answered: {}", sent.kind, answer.is_ok());
                desk.answers(id, answer);
                step
            }
            6 if live => {
                let change = dice.below(12);
                let title = format!("Kettles {}", dice.below(4));
                desk.told(|job| match change {
                    0 => job.answered = true,
                    1 => job.state = State::Decided { approved: None },
                    2 => job.state = State::Discarded,
                    3 | 4 => job.review_reasons = vec![ReviewReason::ReadErrors],
                    5 | 6 => job.review_reasons.clear(),
                    7 | 8 => job.title = Some(title),
                    _ => job.updated_unix += 1,
                });
                format!("news {change}")
            }
            7 if live && dice.one_in(3) => {
                desk.lose();
                open.clear();
                "lost".to_string()
            }
            7 | 8 if !live => {
                desk.connect();
                "connected".to_string()
            }
            9 => {
                let seconds = 1 + dice.below(4) as u64;
                desk.wait(seconds);
                format!("{seconds} s")
            }
            10 | 11 => {
                let fields: Vec<String> = match before.page.as_ref().map(|page| &page.body) {
                    Some(Body::Question(asked)) => {
                        let texts = groups(asked).filter(|group| group.text.is_some()).map(|group| group.field.clone());
                        texts.chain(asked.search.iter().map(|_| SEARCH.to_string())).collect()
                    }
                    _ => vec![row(1), SEARCH.to_string()],
                };
                if let Some(field) = (!fields.is_empty()).then(|| dice.pick(&fields)) {
                    desk.types(field, dice.pick(&texts));
                }
                "a text".to_string()
            }
            // Something that is not on the page: an old press that comes late.
            12 if dice.one_in(4) => {
                let press = match dice.below(6) {
                    0 | 1 => Press::Send,
                    2 => Press::Sure(true),
                    3 => Press::Sure(false),
                    4 => Press::Next,
                    _ => Press::Delete,
                };
                desk.press(press.clone());
                did = Some(press.clone());
                format!("late {press:?}")
            }
            _ => match before.page.as_ref().map(presses) {
                Some(mut presses) => {
                    // A copy that is deleted ends the conversation, so that is wanted seldom.
                    let deletes = before.page.as_ref().is_some_and(|page| {
                        page.buttons.iter().any(|button| button.label == "Delete" && button.press == Press::Sure(true))
                    });
                    if !dice.one_in(5) {
                        presses.retain(|press| *press != Press::Delete && !(deletes && *press == Press::Sure(true)));
                    }
                    let forward = [Press::Next, Press::Send, Press::Sure(true)];
                    let main: Vec<&Press> = presses.iter().filter(|press| forward.contains(press)).collect();
                    let goes_on = !main.is_empty() && dice.one_in(3);
                    let press = if goes_on { *dice.pick(&main) } else { dice.pick(&presses) };
                    desk.press(press.clone());
                    did = Some(press.clone());
                    match press {
                        Press::Choose { field, word } => format!("{word} at {field}"),
                        other => format!("{other:?}"),
                    }
                }
                None => {
                    // The user opens the page again, and the engine asks about the disc once more.
                    desk.jobs = vec![held(&doc)];
                    desk.open(&doc);
                    "open".to_string()
                }
            },
        };
        watched.steps.push(step);
        open.extend(desk.sent[count..].iter().map(|sent| sent.id));
        watched.look(&desk, before, did.as_ref());
        if let Some(page) = desk.reviews.page(&desk.link, &SampleClock) {
            let here = page.list.iter().filter(|line| line.now).count();
            assert_eq!(here, usize::from(!page.list.is_empty()), "{:?}", watched.steps);
        }
    }
    watched.tally
}

#[test]
fn nothing_goes_wrong_by_chance() {
    let mut all = Tally::default();
    for (name, _) in FILES {
        // The two with a file in the way have the most to lose.
        let runs = if ["everything", "file-there"].contains(name) { 4 * RUNS } else { RUNS };
        for run in 0..runs {
            let Tally { answers, replacements, deletions, lost, ends } = converse(name, run);
            all.answers += answers;
            all.replacements += replacements;
            all.deletions += deletions;
            all.lost += lost;
            all.ends += ends;
        }
    }
    let often = [all.answers, all.replacements, all.deletions, all.lost, all.ends];
    assert!(often.iter().all(|count| *count >= 10), "{all:?}");
}
