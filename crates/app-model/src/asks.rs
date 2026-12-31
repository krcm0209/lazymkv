//! What a press on a button of the status page does (design 8.1; Rulings SP-R20 to SP-R22, SP-R30, SP-R33, SP-E3,
//! SP-E34 to SP-E41, SP-E68, SP-E70 and SP-E74): a request to the engine, a question to the user before it, or a
//! program to open. Nothing is sent, asked or opened here. The caller does that, and tells what came of it.
//!
//! A job can change between the look at the page and the press, so the engine may refuse every request. Then the user
//! reads why, and the button works again.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lazymkv_core::record::job_id_shaped;
use serde_json::{json, Value};

use crate::checks::room;
use crate::incoming::Refused;
use crate::pipe::Ids;
use crate::status::{Press, PressedDisc};
use crate::words::{self, filled, with_detail};

/// What the caller is to do. Its `Debug` names the number and the kind only: the rest holds the ID of a job, titles and
/// what somebody typed.
#[derive(Clone, PartialEq)]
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
    /// Ask the user. [`Asks::confirmed`] must follow in every case, with false when the question could not be shown:
    /// until then the button does nothing.
    Ask {
        /// Its number, which no other question has: an old box can still be on the screen when a new one asks the same
        /// (SP-E41).
        id: u64,
        /// The question.
        question: String,
        /// The press that waits for the answer, for `Status::offers`.
        about: Press,
    },
    /// Open `lazymkvctl` with these arguments, in a console of its own (SP-R22). If it does not open, the user reads
    /// [`words::SHEET_NOT_OPENED`].
    Open(Vec<String>),
    /// Say this to the user.
    Tell(String),
    /// The engine copies the disc of this job once more, which `Picture::copy_again_asked` has to know (SP-E3).
    CopiesAgain(String),
    /// The engine goes on with this job, at once or when the work before it is done, which `Picture::tries_again` has
    /// to know (SP-E68).
    TriesAgain(String),
    /// The check that the user asked for has ended, which `Picture::check_ended` has to know (SP-E74).
    Checked,
}

impl fmt::Debug for Do {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Do::Send { id, kind, .. } => {
                return f.debug_struct("Send").field("id", id).field("kind", kind).finish_non_exhaustive();
            }
            Do::Ask { id, .. } => return f.debug_struct("Ask").field("id", id).finish_non_exhaustive(),
            Do::Open(_) => "Open",
            Do::Tell(_) => "Tell",
            Do::CopiesAgain(_) => "CopiesAgain",
            Do::TriesAgain(_) => "TriesAgain",
            Do::Checked => "Checked",
        };
        f.write_str(name)
    }
}

/// In how many seconds the same questions open once in a text window. Nothing tells when it is open, and a double click
/// would open two (SP-E70).
const OPENS_ONCE_IN_S: u64 = 2;

/// The presses of the page that are not done yet.
#[derive(Debug, Default)]
pub struct Asks {
    /// Those whose request has no answer yet.
    pending: BTreeSet<Press>,
    /// The same requests by their numbers.
    sent: BTreeMap<u64, Sent>,
    /// Those whose question is on the screen (SP-E35), by the numbers of the questions.
    asked: BTreeMap<u64, Press>,
    /// Those that opened a program within the last [`OPENS_ONCE_IN_S`], with the Unix time at which it opened.
    opened: BTreeMap<Press, u64>,
}

/// A request that has no answer yet.
#[derive(Debug)]
struct Sent {
    press: Press,
    /// Only for the request before the question of "Delete this copy", which asks how much that is: the disc that the
    /// question is about, and the Unix time of the press.
    then_ask: Option<(PressedDisc, u64)>,
}

impl Asks {
    /// Nothing was pressed yet.
    pub fn new() -> Asks {
        Asks::default()
    }

    /// What a press on a button does at `now_unix`; nothing while the same press waits for an answer of the engine or
    /// the user, or has just opened its questions. `disc` is what `status::disc_of` gives for it.
    ///
    /// Only for a press that `Status::offers` at that moment (SP-E38): after a loss a request goes nowhere, and its
    /// button would wait for the answer until the next [`Asks::lost`].
    pub fn press(&mut self, press: Press, disc: &PressedDisc, ids: &mut Ids, now_unix: u64) -> Vec<Do> {
        let under_way = self.pending.contains(&press) || self.asked.values().any(|asked| *asked == press);
        if under_way || self.has_just_opened(&press, now_unix) {
            return Vec::new();
        }
        match &press {
            Press::AnswerKeep => {
                self.opened.insert(press, now_unix);
                vec![Do::Open(vec!["keep".into(), "ask".into()])]
            }
            Press::TryAgain(job) => self.send("retry", json!({ "job": job }), press, ids),
            Press::DeleteCopy(job) => {
                let payload = json!({ "job": job });
                let sent = Sent { press, then_ask: Some((disc.clone(), now_unix)) };
                self.send_for(sent, "discard_preview", payload, ids)
            }
            Press::CopyAgain(job) => self.send("rip_again", json!({ "job": job }), press, ids),
            Press::Stop(_) => self.ask(ids.next(), filled(words::ASK_STOP, &[("title", &disc.title)]), press),
            Press::CheckAgain(row) => {
                let names: Vec<&String> = row.iter().collect();
                self.send("run_selftest", json!({ "names": names }), press, ids)
            }
            // `Linker` takes the first (SP-E36), and `Reviews` the second, which opens the page about its disc.
            Press::Link(_) | Press::Answer(_) => Vec::new(),
        }
    }

    /// Opens the text window with the questions about `job`, which is a show's (RP-R9), at `now_unix`. None when the
    /// same opened within the last [`OPENS_ONCE_IN_S`].
    pub fn opens_sheet(&mut self, job: &str, now_unix: u64) -> Option<Do> {
        let press = Press::Answer(job.to_string());
        if self.has_just_opened(&press, now_unix) {
            return None;
        }
        let sheet = sheet_of(job);
        if matches!(sheet, Do::Open(_)) {
            self.opened.insert(press, now_unix);
        }
        Some(sheet)
    }

    fn has_just_opened(&mut self, press: &Press, now_unix: u64) -> bool {
        // The difference and not the order: the PC's clock can be set back.
        self.opened.retain(|_, at| now_unix.abs_diff(*at) < OPENS_ONCE_IN_S);
        self.opened.contains_key(press)
    }

    /// The user answered the question `id`. `yes` only while `Status::offers` its press (SP-E38): a Yes that comes too
    /// late is a No. A question from before [`Asks::lost`] counts no more, whatever was asked since (SP-E41).
    pub fn confirmed(&mut self, id: u64, yes: bool, ids: &mut Ids) -> Vec<Do> {
        let Some(about) = self.asked.remove(&id).filter(|_| yes) else { return Vec::new() };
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
    pub fn answered(&mut self, id: u64, result: Result<Value, Refused>) -> Vec<Do> {
        let Some(Sent { press, then_ask }) = self.sent.remove(&id) else { return Vec::new() };
        self.pending.remove(&press);
        match (result.map_err(|refused| refused.message), then_ask, press) {
            (Err(reason), ..) if reason.trim().is_empty() => vec![Do::Tell(words::REFUSED.into())],
            (Err(reason), ..) => vec![Do::Tell(with_detail(words::REFUSED, &reason))],
            // The question takes over the number of its request, which is done.
            (Ok(found), Some((disc, at)), press) => self.ask(id, before_deleting(&disc, &found, at), press),
            (Ok(_), None, Press::CopyAgain(job)) => vec![Do::CopiesAgain(job)],
            (Ok(_), None, Press::TryAgain(job)) => vec![Do::TriesAgain(job)],
            (Ok(_), None, Press::CheckAgain(_)) => vec![Do::Checked],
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

    fn ask(&mut self, id: u64, question: String, about: Press) -> Vec<Do> {
        self.asked.insert(id, about.clone());
        vec![Do::Ask { id, question, about }]
    }
}

/// Opens the text window with the questions about `job`. The arguments go through a command line, so nothing but a
/// job's ID may stand there (SP-R22).
fn sheet_of(job: &str) -> Do {
    match job_id_shaped(job) {
        true => Do::Open(vec!["review".into(), job.into()]),
        false => Do::Tell(words::SHEET_NOT_OPENED.into()),
    }
}

/// The question before the copy of `disc` is deleted. `found` is the engine's answer to `discard_preview`, which it was
/// asked for at `now_unix`. What it does not know is left out, and so is what it says in another way than this app
/// reads: the question matters more.
fn before_deleting(disc: &PressedDisc, found: &Value, now_unix: u64) -> String {
    let Deleting { frees, outcome, aside } = deleting(found, disc.in_library, disc.show, now_unix);
    let mut said = vec![filled(words::ASK_DELETE, &[("title", &disc.title)])];
    said.extend(frees);
    said.push(outcome.to_string());
    said.extend(aside.map(|aside| aside.said));
    said.join(" ")
}

/// What the deletion of a copy frees, costs and leaves, in the words that this question and the review page's have in
/// common ([`crate::review`]). That one knows more, and has words of its own for it.
pub(crate) struct Deleting {
    /// None where the engine could not count it.
    pub(crate) frees: Option<String>,
    /// What the user has to do to have the movie or the episodes, or that the library has them.
    pub(crate) outcome: &'static str,
    /// The files beside the copy that lazymkv moved aside, if there are any.
    pub(crate) aside: Option<Aside>,
}

/// Files of the library that this disc's took the place of.
pub(crate) struct Aside {
    pub(crate) count: u64,
    /// Until when they stay, in Unix seconds. None where they are deleted with the copy, and where the engine names no
    /// day.
    pub(crate) until: Option<u64>,
    /// Whether they stay or go, without the day.
    pub(crate) said: String,
}

/// What is so much later than the question is a day that the user set, and not the moment in which it was asked.
const SOON_S: u64 = 3600;

/// `found` is the engine's answer to `discard_preview`, which came or was asked for at `now_unix`. `in_library`: the
/// movie or the episodes are there already.
///
/// The engine deletes the files that were moved aside on the day that it names. Where they are kept for 0 days that is
/// the moment in which it was asked, and then the pass that deletes the copy deletes them too, or the next one.
pub(crate) fn deleting(found: &Value, in_library: bool, show: bool, now_unix: u64) -> Deleting {
    let number = |key: &str| found.get(key).and_then(Value::as_u64).filter(|number| *number > 0);
    let outcome = match (in_library, show) {
        (false, false) => words::DELETE_COSTS,
        (false, true) => words::DELETE_COSTS_SHOW,
        (true, false) => words::DELETE_LEAVES,
        (true, true) => words::DELETE_LEAVES_SHOW,
    };
    let until = found.get("aside_until_unix").and_then(Value::as_u64);
    let stay = until.is_none_or(|until| until > now_unix.saturating_add(SOON_S));
    let aside = |count: u64| {
        let sentence = match (stay, count) {
            (true, 1) => words::DELETE_KEEPS_ONE,
            (true, _) => words::DELETE_KEEPS,
            (false, 1) => words::DELETE_TAKES_ONE,
            (false, _) => words::DELETE_TAKES,
        };
        let said = filled(sentence, &[("count", &count.to_string())]);
        Aside { count, until: until.filter(|_| stay), said }
    };
    Deleting {
        frees: number("bytes").map(|bytes| filled(words::DELETE_FREES, &[("size", &room(bytes))])),
        outcome,
        aside: number("kept_files").map(aside),
    }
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
        now: u64,
    }

    impl Page {
        /// A press on a button of the lighthouse, a movie.
        fn press(&mut self, press: Press) -> Vec<Do> {
            self.asks.press(press, &movie(LIGHTHOUSE), &mut self.ids, self.now)
        }

        /// The disc of `job` is a show's, and its questions are to open.
        fn opens(&mut self, job: &str) -> Vec<Do> {
            self.asks.opens_sheet(job, self.now).into_iter().collect()
        }

        fn confirmed(&mut self, id: u64, yes: bool) -> Vec<Do> {
            self.asks.confirmed(id, yes, &mut self.ids)
        }

        fn ok(&mut self, id: u64) -> Vec<Do> {
            self.asks.answered(id, Ok(Value::Null))
        }

        fn refused(&mut self, id: u64, reason: &str) -> Vec<Do> {
            self.asks.answered(id, Err(Refused { message: reason.into(), code: None, about: None }))
        }

        fn pending(&self) -> Vec<Press> {
            self.asks.pending().iter().cloned().collect()
        }
    }

    /// The disc of a movie that is not in the library.
    fn movie(title: &str) -> PressedDisc {
        PressedDisc { title: title.into(), ..PressedDisc::default() }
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

    fn ask(id: u64, question: &str, about: &Press) -> Vec<Do> {
        vec![Do::Ask { id, question: question.into(), about: about.clone() }]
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

    /// The question before the copy of `disc` is deleted, once the engine has answered `found`.
    fn question(disc: PressedDisc, found: Value) -> String {
        let mut page = Page::default();
        page.asks.press(delete(), &disc, &mut page.ids, 0);
        match page.asks.answered(1, Ok(found)).as_slice() {
            [Do::Ask { question, about, .. }] if *about == delete() => question.clone(),
            other => panic!("not the question: {other:?}"),
        }
    }

    #[test]
    fn try_again_sends_retry() {
        let mut page = Page::default();
        assert_eq!(page.press(try_again()), about_the_job(1, "retry"));
        assert_eq!(page.pending(), [try_again()]);
        assert_eq!(page.ok(1), [Do::TriesAgain(JOB.into())]);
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
        assert_eq!(page.ok(1), [Do::TriesAgain(JOB.into())]);
        assert_eq!(page.pending(), [Press::TryAgain("another".into()), Press::CheckAgain(None)]);
        assert_eq!(page.press(try_again()), about_the_job(4, "retry"));
    }

    #[test]
    fn stop_asks_first() {
        let mut page = Page::default();
        let question = "Stop copying The Paper Lighthouse? You can start it again later.";
        assert_eq!(page.press(stop()), ask(1, question, &stop()));
        assert_eq!(page.pending(), []);
        assert_eq!(page.confirmed(1, false), []);
        assert_eq!(page.pending(), []);

        assert_eq!(page.press(stop()), ask(2, question, &stop()));
        assert_eq!(page.confirmed(2, true), about_the_job(3, "cancel"));
        // The engine answers only when the step has ended.
        assert_eq!(page.pending(), [stop()]);
        assert_eq!(page.press(stop()), []);
        assert_eq!(page.ok(3), []);
        assert_eq!(page.pending(), []);
    }

    /// The button does not say "Stopping…" before the user said Yes, and still asks only once (SP-E35).
    #[test]
    fn a_question_is_on_the_screen_once() {
        let mut page = Page::default();
        assert_eq!(page.press(stop()).len(), 1);
        assert_eq!(page.press(stop()), []);
        assert_eq!(page.pending(), []);
        assert_eq!(page.press(delete()), about_the_job(2, "discard_preview"));
        assert_eq!(page.asks.answered(2, Ok(json!({ "bytes": 5, "files": 1 }))).len(), 1);
        assert_eq!(page.press(delete()), []);
        assert_eq!(page.pending(), []);
        // The two questions do not stand in for each other, and each is answered once.
        assert_eq!(page.confirmed(1, false), []);
        assert_eq!(page.confirmed(1, true), []);
        assert_eq!(page.confirmed(2, true), about_the_job(3, "discard"));
        assert_eq!(page.confirmed(2, true), []);
        // Nothing has this number.
        assert_eq!(page.confirmed(9, true), []);
    }

    #[test]
    fn deleting_says_how_much() {
        let mut page = Page::default();
        assert_eq!(page.press(delete()), about_the_job(1, "discard_preview"));
        assert_eq!((page.pending(), page.press(delete())), (vec![delete()], vec![]));
        let whole = "Delete the copy of The Paper Lighthouse? This frees 48 GB. To have the movie, you need to put the \
                     disc in again and copy it once more.";
        let found = json!({ "bytes": 48_300_000_000_u64, "files": 3 });
        assert_eq!(page.asks.answered(1, Ok(found)), ask(1, whole, &delete()));
        assert_eq!(page.pending(), []);
        // The disc's identity is not remembered: the payload has the job and nothing else.
        assert_eq!(page.confirmed(1, true), about_the_job(2, "discard"));
        assert_eq!(page.pending(), [delete()]);
        assert_eq!(page.ok(2), []);
        assert_eq!(page.pending(), []);

        let without_size = "Delete the copy of The Paper Lighthouse? To have the movie, you need to put the disc in \
                            again and copy it once more.";
        assert_eq!(question(movie(LIGHTHOUSE), json!({ "unknown": "the staging share did not answer" })), without_size);
        let kept = |files: u64| {
            let found = json!({ "bytes": 48_300_000_000_u64, "files": 3, "kept_files": files, "kept_bytes": 7 });
            question(movie(LIGHTHOUSE), found)
        };
        assert_eq!(kept(2), format!("{whole} 2 older files that lazymkv moved aside stay for now."));
        assert_eq!(kept(1), format!("{whole} 1 older file that lazymkv moved aside stays for now."));
        assert_eq!(kept(0), whole);
    }

    /// Where they are kept for 0 days, the engine names the moment in which it was asked, and deletes them with the
    /// copy.
    #[test]
    fn files_that_are_kept_for_no_day_are_deleted_too() {
        let now = 1_799_150_400;
        let kept = |files: u64, until: u64| {
            let found = json!({ "bytes": 48_300_000_000_u64, "kept_files": files, "aside_until_unix": until });
            let mut page = Page { now, ..Page::default() };
            page.press(delete());
            match page.asks.answered(1, Ok(found)).pop() {
                Some(Do::Ask { question, .. }) => question.split_once("once more. ").expect("two parts").1.to_string(),
                other => panic!("not the question: {other:?}"),
            }
        };
        for today in [now - 60, now, now + 60] {
            assert_eq!(kept(2, today), "2 older files that lazymkv moved aside are deleted too.");
            assert_eq!(kept(1, today), "1 older file that lazymkv moved aside is deleted too.");
        }
        assert_eq!(kept(2, now + 86_400), "2 older files that lazymkv moved aside stay for now.");
        assert_eq!(kept(1, now + 86_400), "1 older file that lazymkv moved aside stays for now.");
    }

    #[test]
    fn deleting_little() {
        let of = |bytes: u64| question(movie(LIGHTHOUSE), json!({ "bytes": bytes, "files": 1 }));
        let end = "To have the movie, you need to put the disc in again and copy it once more.";
        assert_eq!(of(0), format!("Delete the copy of The Paper Lighthouse? {end}"));
        assert_eq!(of(1), format!("Delete the copy of The Paper Lighthouse? This frees less than 1 GB. {end}"));
        assert_eq!(of(999_999_999), of(1));
    }

    #[test]
    fn deleting_a_show_speaks_of_its_episodes() {
        let show = PressedDisc { show: true, ..movie(STATION) };
        assert_eq!(
            question(show, json!({ "bytes": 48_300_000_000_u64, "files": 3 })),
            "Delete the copy of Marmalade Station? This frees 48 GB. To have the episodes, you need to put the disc in \
             again and copy it once more."
        );
    }

    /// The old sentence would be untrue then, and read as if the library's movie goes too (SP-E40).
    #[test]
    fn deleting_leaves_the_library_as_it_is() {
        let found = || json!({ "bytes": 48_300_000_000_u64, "files": 3, "kept_files": 2 });
        let kept = "2 older files that lazymkv moved aside stay for now.";
        let movie = PressedDisc { in_library: true, ..movie(LIGHTHOUSE) };
        let said = "Delete the copy of The Paper Lighthouse? This frees 48 GB. The movie in your library stays.";
        assert_eq!(question(movie, found()), format!("{said} {kept}"));
        let show = PressedDisc { title: STATION.into(), show: true, in_library: true };
        let said = "Delete the copy of Marmalade Station? This frees 48 GB. The episodes in your library stay.";
        assert_eq!(question(show, found()), format!("{said} {kept}"));
    }

    /// Windows' box stays on the screen when the connection is lost, so two of them can ask the same (SP-E41).
    #[test]
    fn an_old_question_does_not_answer_a_new_one() {
        for yes in [true, false] {
            let mut page = Page::default();
            let question = "Stop copying The Paper Lighthouse? You can start it again later.";
            assert_eq!(page.press(stop()), ask(1, question, &stop()));
            page.asks.lost();
            assert_eq!(page.press(stop()), ask(2, question, &stop()));
            assert_eq!(page.confirmed(1, yes), [], "{yes}");
            assert_eq!(page.pending(), [], "{yes}");
            // The new one is still on the screen, and still counts.
            assert_eq!(page.press(stop()), [], "{yes}");
            assert_eq!(page.confirmed(2, true), about_the_job(3, "cancel"), "{yes}");

            page.press(delete());
            page.ok(4);
            page.asks.lost();
            page.press(delete());
            page.ok(5);
            assert_eq!(page.confirmed(4, yes), [], "{yes}");
            assert_eq!(page.confirmed(5, true), about_the_job(6, "discard"), "{yes}");
        }
    }

    /// The question is worth more than its size.
    #[test]
    fn an_answer_that_is_not_as_expected_has_no_size() {
        let without_size = question(movie(LIGHTHOUSE), json!({ "unknown": "a reason" }));
        for found in [
            Value::Null,
            json!([]),
            json!(48),
            json!({}),
            json!({ "bytes": "48", "files": 1, "kept_files": "2" }),
            json!({ "bytes": -5, "kept_files": 1.5 }),
        ] {
            assert_eq!(question(movie(LIGHTHOUSE), found.clone()), without_size, "{found}");
        }
    }

    /// A title is somebody else's text (SP-E27).
    #[test]
    fn a_title_with_braces_is_only_a_title() {
        let said = question(movie("{size} {title}"), json!({ "bytes": 48_300_000_000_u64, "files": 1 }));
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
        page.confirmed(1, true);
        assert_eq!(page.refused(2, reason), tell(refusal));
        assert_eq!(page.pending(), []);
        assert_eq!(page.press(stop()).len(), 1);
        // The deletion itself, after the question.
        assert_eq!(page.press(delete()), about_the_job(4, "discard_preview"));
        page.ok(4);
        page.confirmed(4, true);
        assert_eq!(page.refused(5, reason), tell(refusal));
        assert_eq!(page.press(delete()), about_the_job(6, "discard_preview"));
        // Without a reason nothing stands below the sentence.
        assert_eq!(page.refused(6, " "), tell("lazymkv could not do that."));
    }

    #[test]
    fn a_show_opens_the_sheet() {
        let mut page = Page::default();
        assert_eq!(page.opens(JOB), open(&["review", JOB]));
        assert_eq!(page.pending(), []);
        // The sheet can be closed without an answer, so the button opens it again.
        page.now += 2;
        assert_eq!(page.opens(JOB), open(&["review", JOB]));
        for id in ["", "a & b", "0123456789abcdef0123456789abcdef-1 & b", "0123456789ABCDEF0123456789ABCDEF-1"] {
            let said = tell("lazymkv could not open the questions.");
            // Somebody who presses again reads it again.
            for _ in 0..2 {
                assert_eq!(page.opens(id), said, "{id}");
            }
        }
        assert_eq!(page.pending(), []);
    }

    /// The questions about a disc have a page, and only its document tells whether it is a show.
    #[test]
    fn answer_alone_opens_no_sheet() {
        let mut page = Page::default();
        assert_eq!(page.press(Press::Answer(JOB.into())), []);
        assert_eq!(page.pending(), []);
        assert_eq!(page.opens(JOB), open(&["review", JOB]));
    }

    #[test]
    fn what_to_keep_opens_its_questions() {
        let mut page = Page::default();
        assert_eq!(page.press(Press::AnswerKeep), open(&["keep", "ask"]));
        assert_eq!(page.pending(), []);
    }

    /// SP-E70: a double click would open two consoles with the same questions.
    #[test]
    fn the_same_answer_counts_once_in_two_seconds() {
        type Opens = fn(&mut Page) -> Vec<Do>;
        let sheet: Opens = |page| page.opens(JOB);
        let keep: Opens = |page| page.press(Press::AnswerKeep);
        for (press, opens) in [(sheet, open(&["review", JOB])), (keep, open(&["keep", "ask"]))] {
            let mut page = Page { now: 10_000, ..Page::default() };
            assert_eq!(press(&mut page), opens);
            assert_eq!(press(&mut page), []);
            page.now += 1;
            assert_eq!(press(&mut page), []);
            // The press that did nothing does not count.
            page.now += 1;
            assert_eq!(press(&mut page), opens);
            // The PC's clock is set back by hours.
            page.now -= 9_000;
            assert_eq!(press(&mut page), opens);
        }
        // The questions about another disc open at once.
        let mut page = Page::default();
        let other = "0123456789abcdef0123456789abcdef-2";
        assert_eq!(page.opens(JOB), open(&["review", JOB]));
        assert_eq!(page.opens(other), open(&["review", other]));
        assert_eq!(page.press(Press::AnswerKeep), open(&["keep", "ask"]));
        assert_eq!(page.opens(JOB), []);
    }

    #[test]
    fn check_again() {
        let mut page = Page::default();
        assert_eq!(page.press(Press::CheckAgain(None)), send(1, "run_selftest", json!({ "names": [] })));
        let one = Press::CheckAgain(Some("movies_root".into()));
        assert_eq!(page.press(one.clone()), send(2, "run_selftest", json!({ "names": ["movies_root"] })));
        assert_eq!(page.pending(), [Press::CheckAgain(None), one.clone()]);
        assert_eq!(page.ok(1), [Do::Checked]);
        assert_eq!(page.pending(), [one]);
        assert_eq!(page.ok(2), [Do::Checked]);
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
        assert_eq!(page.confirmed(3, true), []);
        assert_eq!(page.pending(), []);
        assert_eq!(page.press(try_again()), about_the_job(4, "retry"));
        assert_eq!(page.press(stop()).len(), 1);
        assert_eq!(page.confirmed(5, true), about_the_job(6, "cancel"));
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
        assert_eq!(read(page.confirmed(5, true)), Request::Discard { job: job(), remember: None, stamp: None });
        page.press(stop());
        assert_eq!(read(page.confirmed(7, true)), Request::Cancel { job: job() });
    }
}
