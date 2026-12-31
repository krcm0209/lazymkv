//! What a conversation asks of the engine, and what becomes of its answers and of its news (RP-R3 to RP-R7). Which
//! event leads to a request is in the table of [`super`].

use lazymkv_core::ipc::JobSummary;
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::review_doc::{HeldAs, IdentityCandidate, ItemKind, ReviewDoc, DOC_FORMAT, IDENTITY_ID};
use lazymkv_core::review_flow::{Flow, QuestionId};
use lazymkv_core::review_words;
use serde_json::{json, Value};

use super::{
    Comes, Document, End, Failed, Goal, Kind, Line, Out, Sent, Step, Talk, Turn, Waits, What, Why, BY_ITSELF,
};
use crate::incoming::Refused;
use crate::review::movie::{found_nothing, SEARCH};
use crate::review::Notice;
use crate::words::{filled, review as text};

/// So long after the refusal `busy` a request is made once more, in seconds (RP-R6).
const BUSY_FOR: u64 = 3;

impl Talk {
    // ---- What is on its way ----

    /// The numbers of the requests whose answers are still to come.
    pub(super) fn requests(&self) -> Vec<u64> {
        let document = self.document.as_ref().map(|document| &document.turn);
        let turns = document.into_iter().chain(self.search.as_ref().map(|search| &search.turn));
        let out = turns.filter_map(|turn| if let Turn::Out(id) = turn { Some(*id) } else { None });
        let preview = match self.sure.as_ref().map(|sure| &sure.what) {
            Some(What::Delete { preview, .. }) => *preview,
            _ => None,
        };
        out.chain(preview).chain(self.sent.as_ref().map(|sent| sent.id)).collect()
    }

    /// Nothing that goes on can be pressed: a document, or the answer to what was sent, is on its way.
    pub(super) fn waits(&self) -> bool {
        self.document.is_some() || self.sent.is_some()
    }

    /// The job is another one than the document in hand was made with, or that is not known.
    pub(super) fn is_old(&self) -> bool {
        self.seen.as_ref() != Some(&self.line)
    }

    // ---- The document ----

    /// The page opens, again or for the first time.
    pub(super) fn opens(&mut self, out: &mut Out) {
        self.by_itself = 0;
        // One that has not come since the page was left may never come, and nothing else asks for it again.
        if let Some(Document { why, turn: Turn::Out(id), .. }) = self.document {
            out.old.insert(id);
            self.asks(why, Goal::Stay, out);
        }
        self.renews(out);
        // Neither the job's line nor the stamp tells when another file has the place of one in the way (RP-E47).
        if self.has_a_file_in_the_way() && !self.waits() && !out.away {
            self.asks(Why::Changed, Goal::Stay, out);
        }
        self.awaits();
    }

    /// A press waits from now on for the document that is on its way, if one is.
    pub(super) fn awaits(&mut self) {
        self.document.iter_mut().for_each(|document| document.is_awaited = true);
    }

    fn has_a_file_in_the_way(&self) -> bool {
        let mut titles = self.flow.iter().flat_map(|flow| &flow.doc().titles);
        titles.any(|title| title.items.iter().any(|item| item.kind == ItemKind::Collision))
    }

    /// Asks for the document after a press, if the one in hand is an old one.
    pub(super) fn renews(&mut self, out: &mut Out) {
        if self.is_old() && !self.waits() && !out.away {
            self.asks(Why::Changed, Goal::Stay, out);
        }
    }

    /// The same without a press: not for a page that nobody sees, not while somebody types, and not without end.
    fn follows(&mut self, out: &mut Out) {
        if !self.is_old() || self.waits() || out.away || !out.shown || self.is_typing() {
            return;
        }
        if self.by_itself < BY_ITSELF {
            self.by_itself += 1;
            self.asks(Why::Changed, Goal::Stay, out);
        } else if self.flow.is_none() && !self.has_unknown_document() {
            self.fails(text::BUSY.to_string(), Failed { why: Why::Changed, goal: Goal::Stay });
        }
    }

    /// The page says that the app does not know the document that came. That is true until another one comes.
    fn has_unknown_document(&self) -> bool {
        self.notice.as_ref().is_some_and(|notice| notice.text == text::UNKNOWN_QUESTION)
    }

    /// Asks for a document. `goal` is where the press wants to go once it is there, and only on a way forward it is
    /// the document that the answers want: a movie or show that is only picked is an answer on the page and no more, so
    /// the one in hand is asked for again (RP-E62). Nobody waits for it, until [`awaits`](Talk::awaits) says so.
    pub(super) fn asks(&mut self, why: Why, goal: Goal, out: &mut Out) {
        let is_way_on = goal != Goal::Stay;
        // The user went on to something else since the answers wanted it.
        let why = if why == Why::Wish && !is_way_on { Why::Changed } else { why };
        let of_now = |flow: &Flow| flow.wants().filter(|_| is_way_on).unwrap_or_else(|| flow.asked().clone());
        let with = self.flow.as_ref().map(of_now).unwrap_or_default();
        let mut payload = json!(with);
        payload["job"] = json!(self.job);
        let turn = Turn::Out(out.send("review", payload));
        let line = self.line.clone();
        self.document = Some(Document { with, why, goal, is_awaited: false, line, turn, is_second: false });
        self.failed = None;
        // What was said of the last try is not true any more.
        self.notice = self.notice.take().filter(|notice| !notice.again && notice.text != text::UNKNOWN_QUESTION);
    }

    /// The engine's answer to the request `id`, which is one of this conversation.
    pub(super) fn hears(
        &mut self,
        id: u64,
        result: &Result<Value, Refused>,
        now_unix: u64,
        out: &mut Out,
    ) -> Option<End> {
        if let Some(document) = self.document.take_if(|document| document.turn == Turn::Out(id)) {
            return match result {
                Ok(value) => self.document_came(document, value, out),
                Err(refused) => self.document_refused(document, refused, now_unix),
            };
        }
        if let Some(search) = self.search.take_if(|search| search.turn == Turn::Out(id)) {
            return self.search_came(search, result, now_unix, out);
        }
        if let Some(sent) = self.sent.take_if(|sent| sent.id == id) {
            return match result {
                Ok(_) if sent.kind == Kind::Answers => Some(End::Taken),
                Ok(_) => Some(End::Deleted),
                Err(refused) => self.sending_refused(&sent, refused, out),
            };
        }
        if let Some(What::Delete { preview, found, .. }) = self.sure.as_mut().map(|sure| &mut sure.what) {
            *preview = None;
            *found = Some((result.as_ref().ok().cloned().unwrap_or_default(), now_unix));
        }
        None
    }

    fn document_came(&mut self, asked: Document, value: &Value, out: &mut Out) -> Option<End> {
        let read = serde_json::from_value::<ReviewDoc>(value.clone()).ok();
        let Some(doc) = read.filter(|doc| doc.format == DOC_FORMAT && doc.job == self.job) else {
            self.notice = Some(Notice { text: text::UNKNOWN_QUESTION.to_string(), again: false });
            return None;
        };
        if doc.held == HeldAs::Filed {
            return Some(End::NotNeeded);
        }
        self.seen = Some(asked.line.clone());
        let end = match self.flow {
            None => self.begins(doc, asked.is_awaited),
            Some(_) => self.goes_on_with(doc, asked, out),
        };
        if end.is_none() {
            // The job may have changed again since the document was asked for.
            self.follows(out);
        }
        end
    }

    /// The first document.
    fn begins(&mut self, doc: ReviewDoc, is_awaited: bool) -> Option<End> {
        if doc.tv {
            return Some(End::of_a_show(is_awaited));
        }
        let flow = Flow::new(doc);
        let first = flow.questions().into_iter().next();
        self.flow = Some(flow);
        self.is_another = true;
        self.goes_to(first.map_or(Step::LookItOver, |question| Step::Question(question.id)));
        None
    }

    /// A later document (RP-R3). An answer that does not fit any more goes, and the page says so, but not where the
    /// document was asked for because of the user's own answer, such as another movie (RP-E19).
    fn goes_on_with(&mut self, doc: ReviewDoc, asked: Document, out: &mut Out) -> Option<End> {
        let flow = self.flow.as_mut()?;
        // The engine counts the days that a file is kept from the moment in which it is asked, to the second.
        let (stamp, aside_until_unix) = (doc.stamp.clone(), doc.aside_until_unix);
        let is_the_same = ReviewDoc { stamp, aside_until_unix, ..flow.doc().clone() } == doc;
        self.is_another |= !is_the_same;
        let renewed = flow.renew(doc);
        self.given_up = flow.wants().filter(|wish| *wish == asked.with);
        // Not each of the user's answers that is gone was lost. `core` does not name one that another answer settled.
        let lost = self.changed.iter().any(|field| renewed.dropped.contains(field));
        if self.ends_with_a_show(&asked.with) {
            return Some(End::of_a_show(asked.is_awaited));
        }
        let new = renewed.new;
        self.fresh.extend(new.iter().cloned());
        let pressed_at = self.at.clone();
        self.settles_down();
        let is_gone = self.at != pressed_at;

        let is_told = match asked.why {
            Why::OutOfDate => true,
            Why::Changed | Why::LastLook => !is_the_same || lost,
            Why::Wish => false,
        };
        if is_told {
            self.news.get_or_insert_default();
            // It is another page also if only this sentence is new: a press on the one before did not see it.
            self.is_another = true;
        }
        if let Some(news) = &mut self.news {
            news.new.extend(new.iter().cloned());
            news.lost |= lost;
        }
        // What was asked a second time may be another thing now.
        if !is_the_same || asked.why == Why::OutOfDate {
            self.closes_second(out);
        }
        // The last page has not shown what goes out with another document, so a press before it sends nothing, and
        // neither does the yes that it still needs (RP-E48).
        let goal = match asked.goal {
            Goal::Send if !is_the_same => Goal::To(Step::LookItOver),
            goal => goal,
        };
        let comes = if asked.is_awaited { Comes::Waited } else { Comes::ByItself };
        let first = new.first().cloned().map(Step::Question);
        let is_new_here = new.iter().any(|id| self.at == Step::Question(id.clone()));
        match (asked.why, first) {
            // Nobody is taken away from what they write.
            (Why::Changed | Why::OutOfDate | Why::LastLook, Some(_)) if self.is_typing() => {
                self.goes_to(self.at.clone());
            }
            (Why::Changed | Why::OutOfDate | Why::LastLook, Some(first)) => self.goes_to(first),
            (Why::Wish, _) if is_new_here => self.goes_to(self.at.clone()),
            // The press was not about the question that opened in place of the one that is gone.
            _ if is_gone || self.sure.is_some() => {}
            (Why::LastLook, None) if !is_told => return self.passes(goal, Comes::Looked, out),
            _ => return self.passes(goal, comes, out),
        }
        None
    }

    fn document_refused(&mut self, asked: Document, refused: &Refused, now_unix: u64) -> Option<End> {
        match refused.code {
            Some(RefusalCode::Busy) if !asked.is_second => {
                self.document = Some(Document { turn: Turn::Due(now_unix + BUSY_FOR), ..asked });
                return None;
            }
            code => {
                if let Some(end) = self.ends_by(code) {
                    return Some(end);
                }
            }
        }
        let failed = Failed { why: asked.why, goal: asked.goal };
        // Which movie it is can be asked on the open question. No other one opens, since nobody pressed anything.
        let field = refused.about.as_deref().filter(|about| self.is_on_the_page(about)).map(str::to_string);
        match (field, refused.code) {
            (Some(field), Some(code)) if ![RefusalCode::Busy, RefusalCode::AnsweredAlready].contains(&code) => {
                self.stands_at(&field, self.sentence(refused));
                self.failed = Some(failed);
            }
            _ => self.fails(self.sentence(refused), failed),
        }
        None
    }

    /// A document did not come, and can be asked for again.
    pub(super) fn fails(&mut self, sentence: String, failed: Failed) {
        self.notice = Some(Notice { text: sentence, again: true });
        self.failed = Some(failed);
    }

    /// "Try again".
    pub(super) fn tries_again(&mut self, out: &mut Out) {
        if let Some(Failed { why, goal }) = self.failed.take() {
            self.asks(why, goal, out);
            self.awaits();
        }
    }

    /// Why the engine refused something, for the user (RP-R7).
    fn sentence(&self, refused: &Refused) -> String {
        let about = refused.about.as_deref();
        match (refused.code, &self.flow) {
            (Some(RefusalCode::Busy), _) => text::BUSY.to_string(),
            (Some(code), Some(flow)) => {
                review_words::refusal(flow.doc(), code, about).unwrap_or_else(|| refused.message.clone())
            }
            // `core` has its sentences for the document's movie or show, and there is none yet. So whatever a first
            // `review` is refused with, as with `answered_already`, is told of as if the engine were busy.
            (Some(code), None) if code != RefusalCode::Other => text::BUSY.to_string(),
            _ => refused.message.clone(),
        }
    }

    // ---- The search ----

    pub(super) fn searches(&mut self, query: String, out: &mut Out) {
        out.old.extend(self.search.take().and_then(|search| match search.turn {
            Turn::Out(id) => Some(id),
            Turn::Due(_) => None,
        }));
        let turn = Turn::Out(out.send("identity_search", json!({"job": self.job, "query": query})));
        self.settled = Some(query.clone());
        self.search = Some(Waits { query, turn, is_second: false });
    }

    fn search_came(
        &mut self,
        search: Waits,
        result: &Result<Value, Refused>,
        now_unix: u64,
        out: &mut Out,
    ) -> Option<End> {
        let refused = match result {
            Ok(value) => {
                let list = value.get("results").cloned().unwrap_or_default();
                match serde_json::from_value::<Vec<IdentityCandidate>>(list) {
                    Ok(list) if !list.is_empty() => self.found = Some(list),
                    // The list stays as it was.
                    Ok(_) => self.says_at_the_search(found_nothing(&search.query)),
                    Err(_) => self.says_at_the_search(self.sentence(&Refused::by_code(RefusalCode::TmdbSilent))),
                }
                return None;
            }
            Err(refused) => refused,
        };
        match refused.code {
            Some(RefusalCode::Busy) if !search.is_second => {
                self.search = Some(Waits { turn: Turn::Due(now_unix + BUSY_FOR), ..search });
            }
            Some(RefusalCode::AnsweredAlready) if self.line.end().is_none() && !self.waits() => {
                self.asks(Why::OutOfDate, Goal::Stay, out);
            }
            code => match self.ends_by(code) {
                Some(end) => return Some(end),
                None => self.says_at_the_search(self.sentence(refused)),
            },
        }
        None
    }

    /// What came of a search stands beside it, and nowhere if its question is not open any more.
    fn says_at_the_search(&mut self, sentence: String) {
        if self.at == Step::Question(QuestionId::Identity) {
            self.stands_at(SEARCH, sentence);
        }
    }

    // ---- The answers and the deletion ----

    pub(super) fn sends(&mut self, kind: Kind, payload: Value, out: &mut Out) {
        let request = if kind == Kind::Answers { "review_action" } else { "discard" };
        self.sent = Some(Sent { kind, id: out.send(request, payload) });
    }

    fn sending_refused(&mut self, sent: &Sent, refused: &Refused, out: &mut Out) -> Option<End> {
        // What the job's line said meanwhile counts now.
        if let Some(end) = self.line.end().or_else(|| self.ends_by(refused.code)) {
            return Some(end);
        }
        if let Some(RefusalCode::OutOfDate | RefusalCode::AnsweredAlready) = refused.code {
            self.closes_second(out);
            // Answers are sent from the last page, and it is looked over again. A deletion was asked about where the
            // user was.
            let goal = if sent.kind == Kind::Answers { Goal::To(Step::LookItOver) } else { Goal::Stay };
            self.asks(Why::OutOfDate, goal, out);
            return None;
        }
        let sentence = self.sentence(refused);
        let place = refused.about.as_deref().filter(|_| sent.kind == Kind::Answers);
        match place.and_then(|about| self.place_of(about)) {
            Some((step, field)) => {
                self.goes_to(step);
                self.stands_at(&field, sentence);
            }
            None => self.notice = Some(Notice { text: sentence, again: false }),
        }
        self.follows(out);
        None
    }

    /// Asks what the deletion would free.
    pub(super) fn previews(&mut self, out: &mut Out) {
        let Some(What::Delete { preview, found, .. }) = self.sure.as_mut().map(|sure| &mut sure.what) else { return };
        if out.away {
            *found = Some((Value::Null, 0));
            return;
        }
        out.old.extend(preview.take());
        *preview = Some(out.send("discard_preview", json!({"job": self.job})));
        // A size that is known already stays until the new one is there.
        *found = found.take().filter(|(value, _)| !value.is_null());
    }

    // ---- News of the job, and of the connection ----

    pub(super) fn told(&mut self, job: &JobSummary, out: &mut Out) -> Option<End> {
        self.line = Line::of(job);
        if self.sent.is_some() {
            // The engine tells of the job before it answers. Only the answer decides (RP-R5).
            return None;
        }
        let end = self.ends_by_the_line();
        if end.is_none() {
            self.follows(out);
        }
        end
    }

    /// The first word of an engine after a new connection. `job` is None when it does not list the job any more. Then
    /// nobody knows what became of it, also if the answers or the deletion were on their way (RP-E24).
    pub(super) fn connected(&mut self, job: Option<&JobSummary>, out: &mut Out) -> Option<End> {
        let Some(job) = job else { return Some(End::NotNeeded) };
        self.line = Line::of(job);
        self.seen = None;
        let end = self.ends_by_the_line();
        if end.is_none() {
            self.follows(out);
            // Counted with the document, so that no engine that goes away each time is asked without end.
            if self.document.is_some() {
                self.previews(out);
            }
        }
        end
    }

    /// How the conversation ends by what the engine says of the job. If the connection was lost while the answers were
    /// on their way, this is how it is known whether they were taken.
    fn ends_by_the_line(&mut self) -> Option<End> {
        let answers = std::mem::take(&mut self.unsure);
        self.line.end().map(|end| if answers && end == End::NotNeeded { End::Taken } else { end })
    }

    /// How the refusal `code` ends the conversation, if it does. `answered_already` does only where the job's line
    /// agrees (RP-E25): the engine tells of the job before it replies, and an end would throw the answers away.
    fn ends_by(&self, code: Option<RefusalCode>) -> Option<End> {
        match code? {
            RefusalCode::AnsweredAlready => self.line.end(),
            RefusalCode::NotWaiting | RefusalCode::NoJob => Some(End::NotNeeded),
            _ => None,
        }
    }

    /// The connection is gone, and with it the answers to all that was asked.
    pub(super) fn lost(&mut self) {
        self.document = None;
        self.search = None;
        if let Some(sent) = self.sent.take() {
            self.unsure = sent.kind == Kind::Answers;
        }
        if let Some(What::Delete { preview, found, .. }) = self.sure.as_mut().map(|sure| &mut sure.what) {
            if preview.take().is_some() && found.is_none() {
                *found = Some((Value::Null, 0));
            }
        }
    }

    /// Makes what was refused as `busy` once more, when its time has come. A time that lies further ahead than the wait
    /// was set before the PC's clock was set back, and has come too.
    pub(super) fn tick(&mut self, now_unix: u64, out: &mut Out) {
        let is_soon = now_unix + 1..=now_unix + BUSY_FOR;
        let is_due = |turn: &Turn| matches!(turn, Turn::Due(at) if !is_soon.contains(at)) && !out.away;
        let document = self.document.take_if(|document| is_due(&document.turn));
        let search = self.search.take_if(|search| is_due(&search.turn));
        if let Some(Document { why, goal, is_awaited, .. }) = document {
            self.asks(why, goal, out);
            self.document.iter_mut().for_each(|document| {
                (document.is_awaited, document.is_second) = (is_awaited, true);
            });
        }
        if let Some(Waits { query, .. }) = search {
            self.searches(query, out);
            self.search.iter_mut().for_each(|search| search.is_second = true);
        }
    }

    /// What the page says of the documents that came since the last press. A question that has gone again counts no
    /// more.
    pub(super) fn what_changed(&self) -> Option<String> {
        let news = self.news.as_ref()?;
        let new = self.questions().iter().filter(|question| news.new.contains(&question.id)).count();
        Some(match new {
            // `core`'s own sentence for it is the first half of the others.
            0 if news.lost => self.sentence(&Refused::by_code(RefusalCode::OutOfDate)),
            0 => text::CHANGED_NOTHING.to_string(),
            1 => text::CHANGED_ONE.to_string(),
            _ => filled(text::CHANGED_SOME, &[("number", &new.to_string())]),
        })
    }

    /// Whether the open question is the one about the movie, and `about` is that. Also where it has no list: what is
    /// refused stands at the search then.
    fn is_on_the_page(&self, about: &str) -> bool {
        about == IDENTITY_ID && self.at == Step::Question(QuestionId::Identity)
    }
}

impl Refused {
    /// A refusal without the engine's words, for `core`'s sentence.
    pub(super) fn by_code(code: RefusalCode) -> Refused {
        Refused { message: String::new(), code: Some(code), about: None }
    }
}
