//! What a press on a button of the status page does (design 8.1; Rulings SP-R20 to SP-R22, SP-R30, SP-R33, SP-E3 and
//! SP-E34 to SP-E39): a request to the engine, a question to the user before it, or a program to open. Nothing is sent,
//! asked or opened here. The caller does that, and tells what came of it.
//!
//! A job can change between the look at the page and the press, so the engine may refuse every request. Then the user
//! reads why, and the button works again.

use std::collections::{BTreeMap, BTreeSet};

use lazymkv_core::record::job_id_shaped;
use serde_json::{json, Value};

use crate::checks::room;
use crate::pipe::Ids;
use crate::status::Press;
use crate::words::{self, filled, with_detail};

/// What the caller is to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Send a request to the engine. Its answer goes to [`Asks::answered`].
    Send {
        /// Its number.
        id: u64,
        /// Its name on the pipe.
        kind: &'static str,
        /// What it says.
        payload: Value,
    },
    /// Ask the user. Yes or No goes to [`Asks::confirmed`], with `about`.
    Ask {
        /// The question.
        question: String,
        /// The press that waits for it.
        about: Press,
    },
    /// Open `lazymkvctl` with these arguments, in a console of its own (SP-R22). If it does not open, the user reads
    /// [`words::SHEET_NOT_OPENED`].
    Open(Vec<String>),
    /// Say this to the user.
    Tell(String),
    /// The engine copies the disc of this job once more, which `Picture::copy_again_asked` has to know (SP-E3).
    CopiesAgain(String),
}

/// The presses of the page that are not done yet.
#[derive(Debug, Default)]
pub struct Asks {
    /// Those whose request has no answer yet.
    pending: BTreeSet<Press>,
    /// The same requests by their numbers.
    sent: BTreeMap<u64, Sent>,
    /// Those whose question is on the screen (SP-E35).
    asked: BTreeSet<Press>,
}

/// A request that has no answer yet.
#[derive(Debug)]
struct Sent {
    press: Press,
    /// Only for the request before the question of "Delete this copy", which asks how much that is: what the question
    /// calls the disc, and whether it is a show's.
    then_ask: Option<(String, bool)>,
}

impl Asks {
    /// Nothing was pressed yet.
    pub fn new() -> Asks {
        Asks::default()
    }

    /// What a press on a button does; nothing while the same press waits for an answer of the engine or the user.
    /// `title` and `show` are what `status::title_and_show` gives for it (SP-E34).
    ///
    /// Only for a press that `Status::offers` at that moment (SP-E38): after a loss a request goes nowhere, and its
    /// button would wait for the answer until the next [`Asks::lost`].
    pub fn press(&mut self, press: Press, title: &str, show: bool, ids: &mut Ids) -> Vec<Do> {
        if self.pending.contains(&press) || self.asked.contains(&press) {
            return Vec::new();
        }
        match &press {
            Press::Answer(job) if job_id_shaped(job) => vec![Do::Open(vec!["review".into(), job.clone()])],
            // The arguments go through a command line, so nothing else may stand there (SP-R22).
            Press::Answer(_) => vec![Do::Tell(words::SHEET_NOT_OPENED.into())],
            Press::AnswerKeep => vec![Do::Open(vec!["keep".into(), "ask".into()])],
            Press::TryAgain(job) => self.send("retry", json!({ "job": job }), press, ids),
            Press::DeleteCopy(job) => {
                let payload = json!({ "job": job });
                let sent = Sent { press, then_ask: Some((title.into(), show)) };
                self.send_for(sent, "discard_preview", payload, ids)
            }
            Press::CopyAgain(job) => self.send("rip_again", json!({ "job": job }), press, ids),
            Press::Stop(_) => self.ask(filled(words::ASK_STOP, &[("title", title)]), press),
            Press::CheckAgain(row) => {
                let names: Vec<&String> = row.iter().collect();
                self.send("run_selftest", json!({ "names": names }), press, ids)
            }
            // SP-E36: `Linker` takes these.
            Press::Link(_) => Vec::new(),
        }
    }

    /// The user answered the question about the press `about`. `yes` only while `Status::offers` that press (SP-E38): a
    /// Yes that comes too late is a No. A question from before [`Asks::lost`] counts no more.
    pub fn confirmed(&mut self, about: Press, yes: bool, ids: &mut Ids) -> Vec<Do> {
        if !self.asked.remove(&about) || !yes {
            return Vec::new();
        }
        match &about {
            Press::Stop(job) => self.send("cancel", json!({ "job": job }), about, ids),
            Press::DeleteCopy(job) => self.send("discard", json!({ "job": job }), about, ids),
            // Nothing is asked before these.
            Press::Answer(_)
            | Press::AnswerKeep
            | Press::TryAgain(_)
            | Press::CopyAgain(_)
            | Press::CheckAgain(_)
            | Press::Link(_) => Vec::new(),
        }
    }

    /// The engine answered the request `id`: Err is why it refused. A number that is not of here changes nothing.
    pub fn answered(&mut self, id: u64, result: Result<Value, String>) -> Vec<Do> {
        let Some(Sent { press, then_ask }) = self.sent.remove(&id) else { return Vec::new() };
        self.pending.remove(&press);
        match (result, then_ask, press) {
            (Err(reason), ..) if reason.trim().is_empty() => vec![Do::Tell(words::REFUSED.into())],
            (Err(reason), ..) => vec![Do::Tell(with_detail(words::REFUSED, &reason))],
            (Ok(found), Some((title, show)), press) => self.ask(before_deleting(&title, show, &found), press),
            (Ok(_), None, Press::CopyAgain(job)) => vec![Do::CopiesAgain(job)],
            (Ok(_), None, _) => Vec::new(),
        }
    }

    /// The connection was lost. No answer comes any more, so every button is free again.
    pub fn lost(&mut self) {
        self.pending.clear();
        self.sent.clear();
        self.asked.clear();
    }

    /// The presses whose request has no answer yet, for `status::status`. One whose question is on the screen is not
    /// among them: nothing is being done about it yet (SP-E35).
    pub fn pending(&self) -> &BTreeSet<Press> {
        &self.pending
    }

    /// Sends the request that does what `press` is for.
    fn send(&mut self, kind: &'static str, payload: Value, press: Press, ids: &mut Ids) -> Vec<Do> {
        self.send_for(Sent { press, then_ask: None }, kind, payload, ids)
    }

    fn send_for(&mut self, sent: Sent, kind: &'static str, payload: Value, ids: &mut Ids) -> Vec<Do> {
        let id = ids.next();
        self.pending.insert(sent.press.clone());
        self.sent.insert(id, sent);
        vec![Do::Send { id, kind, payload }]
    }

    fn ask(&mut self, question: String, about: Press) -> Vec<Do> {
        self.asked.insert(about.clone());
        vec![Do::Ask { question, about }]
    }
}

/// The question before the copy of `title` is deleted. `found` is the engine's answer to `discard_preview`. What it
/// does not know is left out, and so is what it says in another way than this app reads: the question matters more.
fn before_deleting(title: &str, show: bool, found: &Value) -> String {
    let number = |key: &str| found.get(key).and_then(Value::as_u64).filter(|number| *number > 0);
    let mut said = vec![filled(words::ASK_DELETE, &[("title", title)])];
    said.extend(number("bytes").map(|bytes| filled(words::DELETE_FREES, &[("size", &room(bytes))])));
    said.push(if show { words::DELETE_COSTS_SHOW } else { words::DELETE_COSTS }.into());
    said.extend(number("kept_files").map(|count| match count {
        1 => words::DELETE_KEEPS_ONE.into(),
        _ => filled(words::DELETE_KEEPS, &[("count", &count.to_string())]),
    }));
    said.join(" ")
}

#[cfg(test)]
mod tests {
    use lazymkv_core::ipc::{parse_request, Envelope, Request, PROTOCOL_VERSION};

    use super::*;
    use crate::link::LinkPress;

    /// A job's ID as the engine makes them.
    const JOB: &str = "0123456789abcdef0123456789abcdef-1";
    const LIGHTHOUSE: &str = "The Paper Lighthouse";
    const STATION: &str = "Marmalade Station";

    /// The page's buttons, and the source of the requests' numbers.
    #[derive(Default)]
    struct Page {
        asks: Asks,
        ids: Ids,
    }

    impl Page {
        /// A press on a button of the lighthouse, a movie.
        fn press(&mut self, press: Press) -> Vec<Do> {
            self.asks.press(press, LIGHTHOUSE, false, &mut self.ids)
        }

        fn confirmed(&mut self, about: Press, yes: bool) -> Vec<Do> {
            self.asks.confirmed(about, yes, &mut self.ids)
        }

        fn ok(&mut self, id: u64) -> Vec<Do> {
            self.asks.answered(id, Ok(Value::Null))
        }

        fn refused(&mut self, id: u64, reason: &str) -> Vec<Do> {
            self.asks.answered(id, Err(reason.into()))
        }

        fn pending(&self) -> Vec<Press> {
            self.asks.pending().iter().cloned().collect()
        }
    }

    fn send(id: u64, kind: &'static str, payload: Value) -> Vec<Do> {
        vec![Do::Send { id, kind, payload }]
    }

    fn about_the_job(id: u64, kind: &'static str) -> Vec<Do> {
        send(id, kind, json!({ "job": JOB }))
    }

    fn tell(text: &str) -> Vec<Do> {
        vec![Do::Tell(text.into())]
    }

    fn ask(question: &str, about: &Press) -> Vec<Do> {
        vec![Do::Ask { question: question.into(), about: about.clone() }]
    }

    fn open(arguments: &[&str]) -> Vec<Do> {
        vec![Do::Open(arguments.iter().map(|argument| argument.to_string()).collect())]
    }

    fn try_again() -> Press {
        Press::TryAgain(JOB.into())
    }

    fn stop() -> Press {
        Press::Stop(JOB.into())
    }

    fn delete() -> Press {
        Press::DeleteCopy(JOB.into())
    }

    /// The question before the copy of the disc `title` is deleted, once the engine has answered `found`.
    fn question(title: &str, show: bool, found: Value) -> String {
        let mut page = Page::default();
        page.asks.press(delete(), title, show, &mut page.ids);
        match page.asks.answered(1, Ok(found)).as_slice() {
            [Do::Ask { question, about }] if *about == delete() => question.clone(),
            other => panic!("not the question: {other:?}"),
        }
    }

    #[test]
    fn try_again_sends_retry() {
        let mut page = Page::default();
        assert_eq!(page.press(try_again()), about_the_job(1, "retry"));
        assert_eq!(page.pending(), [try_again()]);
        assert_eq!(page.ok(1), []);
        assert_eq!(page.pending(), []);
    }

    #[test]
    fn a_second_press_waits_for_the_first() {
        let mut page = Page::default();
        assert_eq!(page.press(try_again()), about_the_job(1, "retry"));
        assert_eq!(page.press(try_again()), []);
        // Another button does not wait for it, nor does the same one of another job.
        assert_eq!(page.press(Press::CheckAgain(None)), send(2, "run_selftest", json!({ "names": [] })));
        assert_eq!(page.press(Press::TryAgain("another".into())), send(3, "retry", json!({ "job": "another" })));
        // An answer to a request of somebody else in the app, or to none, frees nothing.
        assert_eq!(page.ok(9), []);
        assert_eq!(page.press(try_again()), []);
        assert_eq!(page.ok(1), []);
        assert_eq!(page.pending(), [Press::TryAgain("another".into()), Press::CheckAgain(None)]);
        assert_eq!(page.press(try_again()), about_the_job(4, "retry"));
    }

    #[test]
    fn stop_asks_first() {
        let mut page = Page::default();
        let question = "Stop copying The Paper Lighthouse? You can start it again later.";
        assert_eq!(page.press(stop()), ask(question, &stop()));
        assert_eq!(page.pending(), []);
        assert_eq!(page.confirmed(stop(), false), []);
        assert_eq!(page.pending(), []);

        assert_eq!(page.press(stop()), ask(question, &stop()));
        assert_eq!(page.confirmed(stop(), true), about_the_job(1, "cancel"));
        // The engine answers only when the step has ended.
        assert_eq!(page.pending(), [stop()]);
        assert_eq!(page.press(stop()), []);
        assert_eq!(page.ok(1), []);
        assert_eq!(page.pending(), []);
    }

    /// The button does not say "Stopping…" before the user said Yes, and still asks only once (SP-E35).
    #[test]
    fn a_question_is_on_the_screen_once() {
        let mut page = Page::default();
        assert_eq!(page.press(stop()).len(), 1);
        assert_eq!(page.press(stop()), []);
        assert_eq!(page.pending(), []);
        assert_eq!(page.press(delete()), about_the_job(1, "discard_preview"));
        assert_eq!(page.asks.answered(1, Ok(json!({ "bytes": 5, "files": 1 }))).len(), 1);
        assert_eq!(page.press(delete()), []);
        assert_eq!(page.pending(), []);
        // The two questions do not stand in for each other, and each is answered once.
        assert_eq!(page.confirmed(stop(), false), []);
        assert_eq!(page.confirmed(stop(), true), []);
        assert_eq!(page.confirmed(delete(), true), about_the_job(2, "discard"));
        assert_eq!(page.confirmed(delete(), true), []);
        // Nothing asks before these.
        assert_eq!(page.confirmed(try_again(), true), []);
    }

    #[test]
    fn deleting_says_how_much() {
        let mut page = Page::default();
        assert_eq!(page.press(delete()), about_the_job(1, "discard_preview"));
        assert_eq!((page.pending(), page.press(delete())), (vec![delete()], vec![]));
        let whole = "Delete the copy of The Paper Lighthouse? This frees 48 GB. To have the movie, you need to put the \
                     disc in again and copy it once more.";
        let found = json!({ "bytes": 48_300_000_000_u64, "files": 3 });
        assert_eq!(page.asks.answered(1, Ok(found)), ask(whole, &delete()));
        assert_eq!(page.pending(), []);
        // The disc's identity is not remembered: the payload has the job and nothing else.
        assert_eq!(page.confirmed(delete(), true), about_the_job(2, "discard"));
        assert_eq!(page.pending(), [delete()]);
        assert_eq!(page.ok(2), []);
        assert_eq!(page.pending(), []);

        let without_size = "Delete the copy of The Paper Lighthouse? To have the movie, you need to put the disc in \
                            again and copy it once more.";
        assert_eq!(question(LIGHTHOUSE, false, json!({ "unknown": "the staging share did not answer" })), without_size);
        let kept = |files: u64| {
            let found = json!({ "bytes": 48_300_000_000_u64, "files": 3, "kept_files": files, "kept_bytes": 7 });
            question(LIGHTHOUSE, false, found)
        };
        assert_eq!(kept(2), format!("{whole} 2 older files that lazymkv moved aside stay for now."));
        assert_eq!(kept(1), format!("{whole} 1 older file that lazymkv moved aside stays for now."));
        assert_eq!(kept(0), whole);
    }

    #[test]
    fn deleting_little() {
        let of = |bytes: u64| question(LIGHTHOUSE, false, json!({ "bytes": bytes, "files": 1 }));
        let end = "To have the movie, you need to put the disc in again and copy it once more.";
        assert_eq!(of(0), format!("Delete the copy of The Paper Lighthouse? {end}"));
        assert_eq!(of(1), format!("Delete the copy of The Paper Lighthouse? This frees less than 1 GB. {end}"));
        assert_eq!(of(999_999_999), of(1));
    }

    #[test]
    fn deleting_a_show_speaks_of_its_episodes() {
        assert_eq!(
            question(STATION, true, json!({ "bytes": 48_300_000_000_u64, "files": 3 })),
            "Delete the copy of Marmalade Station? This frees 48 GB. To have the episodes, you need to put the disc in \
             again and copy it once more."
        );
    }

    /// The question is worth more than its size.
    #[test]
    fn an_answer_that_is_not_as_expected_has_no_size() {
        let without_size = question(LIGHTHOUSE, false, json!({ "unknown": "a reason" }));
        for found in [
            Value::Null,
            json!([]),
            json!(48),
            json!({}),
            json!({ "bytes": "48", "files": 1, "kept_files": "2" }),
            json!({ "bytes": -5, "kept_files": 1.5 }),
        ] {
            assert_eq!(question(LIGHTHOUSE, false, found.clone()), without_size, "{found}");
        }
    }

    /// A title is somebody else's text (SP-E27).
    #[test]
    fn a_title_with_braces_is_only_a_title() {
        let said = question("{size} {title}", false, json!({ "bytes": 48_300_000_000_u64, "files": 1 }));
        assert!(said.starts_with("Delete the copy of {size} {title}? This frees 48 GB. "), "{said}");
    }

    #[test]
    fn a_refusal_is_said_with_its_reason() {
        let refusal = "lazymkv could not do that.\n\njob a-1 has no running step: it is Filed";
        let reason = "job a-1 has no running step: it is Filed";
        for press in [try_again(), Press::CopyAgain(JOB.into()), Press::CheckAgain(None), delete()] {
            let mut page = Page::default();
            assert_eq!(page.press(press.clone()).len(), 1);
            assert_eq!(page.refused(1, reason), tell(refusal), "{press:?}");
            assert_eq!(page.pending(), []);
            // The button works again.
            assert!(matches!(page.press(press.clone()).as_slice(), [Do::Send { id: 2, .. }]), "{press:?}");
        }
        let mut page = Page::default();
        page.press(stop());
        page.confirmed(stop(), true);
        assert_eq!(page.refused(1, reason), tell(refusal));
        assert_eq!(page.pending(), []);
        assert_eq!(page.press(stop()).len(), 1);
        // The deletion itself, after the question.
        page.press(delete());
        page.asks.answered(2, Ok(Value::Null));
        page.confirmed(delete(), true);
        assert_eq!(page.refused(3, reason), tell(refusal));
        assert_eq!(page.press(delete()), about_the_job(4, "discard_preview"));
        // Without a reason nothing stands below the sentence.
        assert_eq!(page.refused(4, " "), tell("lazymkv could not do that."));
    }

    #[test]
    fn answer_opens_the_sheet() {
        let mut page = Page::default();
        let answer = Press::Answer(JOB.into());
        assert_eq!(page.press(answer.clone()), open(&["review", JOB]));
        assert_eq!(page.pending(), []);
        // The sheet can be closed without an answer, so the button opens it again.
        assert_eq!(page.press(answer), open(&["review", JOB]));
        for id in ["", "a & b", "0123456789abcdef0123456789abcdef-1 & b", "0123456789ABCDEF0123456789ABCDEF-1"] {
            let said = tell("lazymkv could not open the questions.");
            assert_eq!(page.press(Press::Answer(id.into())), said, "{id}");
        }
        assert_eq!(page.pending(), []);
    }

    #[test]
    fn what_to_keep_opens_its_questions() {
        let mut page = Page::default();
        assert_eq!(page.press(Press::AnswerKeep), open(&["keep", "ask"]));
        assert_eq!(page.pending(), []);
    }

    #[test]
    fn check_again() {
        let mut page = Page::default();
        assert_eq!(page.press(Press::CheckAgain(None)), send(1, "run_selftest", json!({ "names": [] })));
        let one = Press::CheckAgain(Some("movies_root".into()));
        assert_eq!(page.press(one.clone()), send(2, "run_selftest", json!({ "names": ["movies_root"] })));
        assert_eq!(page.pending(), [Press::CheckAgain(None), one.clone()]);
        assert_eq!(page.ok(1), []);
        assert_eq!(page.pending(), [one]);
    }

    #[test]
    fn copy_it_again_is_told_once_the_engine_agreed() {
        let mut page = Page::default();
        let again = Press::CopyAgain(JOB.into());
        assert_eq!(page.press(again.clone()), about_the_job(1, "rip_again"));
        assert_eq!(page.pending(), [again]);
        assert_eq!(page.ok(1), [Do::CopiesAgain(JOB.into())]);
        assert_eq!(page.pending(), []);
    }

    #[test]
    fn a_lost_connection_frees_the_buttons() {
        let mut page = Page::default();
        page.press(try_again());
        page.press(delete());
        page.press(stop());
        page.asks.lost();
        assert_eq!(page.pending(), []);
        // What comes late belongs to nothing.
        assert_eq!(page.refused(1, "a reason"), []);
        assert_eq!(page.asks.answered(2, Ok(json!({ "bytes": 5, "files": 1 }))), []);
        assert_eq!(page.confirmed(stop(), true), []);
        assert_eq!(page.pending(), []);
        assert_eq!(page.press(try_again()), about_the_job(3, "retry"));
        assert_eq!(page.press(stop()).len(), 1);
        assert_eq!(page.confirmed(stop(), true), about_the_job(4, "cancel"));
    }

    /// `Linker` answers these (SP-E36).
    #[test]
    fn a_press_about_the_connection_is_not_for_here() {
        let mut page = Page::default();
        for press in [LinkPress::Start, LinkPress::Repair, LinkPress::TryAgain, LinkPress::Restart] {
            assert_eq!(page.press(Press::Link(press)), []);
        }
        assert_eq!(page.pending(), []);
    }

    /// The engine reads each request as what the button says.
    #[test]
    fn the_engine_understands_every_request() {
        let read = |done: Vec<Do>| match done.as_slice() {
            [Do::Send { id, kind, payload }] => {
                let line = Envelope {
                    v: PROTOCOL_VERSION,
                    kind: kind.to_string(),
                    id: Some(*id),
                    payload: payload.clone(),
                };
                parse_request(&serde_json::to_string(&line).unwrap()).expect("a request of the engine").1
            }
            other => panic!("not one request: {other:?}"),
        };
        let mut page = Page::default();
        let job = || JOB.to_string();
        assert_eq!(read(page.press(try_again())), Request::Retry { job: job() });
        assert_eq!(read(page.press(Press::CopyAgain(job()))), Request::RipAgain { job: job() });
        assert_eq!(read(page.press(Press::CheckAgain(None))), Request::RunSelftest { names: Vec::new() });
        let one = Press::CheckAgain(Some("java".into()));
        assert_eq!(read(page.press(one)), Request::RunSelftest { names: vec!["java".into()] });
        assert_eq!(read(page.press(delete())), Request::DiscardPreview { job: job() });
        page.ok(5);
        assert_eq!(read(page.confirmed(delete(), true)), Request::Discard { job: job(), remember: None });
        page.press(stop());
        assert_eq!(read(page.confirmed(stop(), true)), Request::Cancel { job: job() });
    }
}
