//! The page of a conversation: what the parts of `review` make of its answers, with what is on its way.

use lazymkv_core::review_flow::QuestionId;

use super::{Talk, What};
use crate::link::Link;
use crate::review::last::{before_deleting, before_replacing, last, sends, Sure};
use crate::review::{
    known_as, list, question, reads, sign, with_known_answers, Body, Notice, Press, ReviewButton, ReviewPage, Step,
    View,
};
use crate::status::{away_says, followed_by, SignText};
use crate::times::Clock;
use crate::words::{self, review as text};

/// For what only asks which answers there are. No time is in it.
pub(super) struct NoClock;

impl Clock for NoClock {
    fn time(&self, _: u64) -> String {
        String::new()
    }

    fn date(&self, _: u64) -> String {
        String::new()
    }

    fn day(&self, _: u64) -> String {
        String::new()
    }
}

impl Talk {
    /// None before the first document.
    pub(super) fn view<'a>(&'a self, clock: &'a dyn Clock) -> Option<View<'a>> {
        Some(View {
            flow: self.flow.as_ref()?,
            disc: &self.disc,
            at: &self.at,
            found: self.found.as_deref(),
            picked: self.picked.as_ref(),
            typed: &self.typed,
            problems: &self.problems,
            played: &self.played,
            not_opened: &self.not_opened,
            copied: self.copied.as_ref().filter(|it| it.is_there).map(|it| (it.field.as_str(), it.path.as_str())),
            unfolded: self.unfolded,
            reached: &self.reached,
            waits: self.is_searching(),
            clock,
        })
    }

    /// What the disc is called within a sentence.
    pub(super) fn called(&self) -> String {
        self.view(&NoClock).as_ref().and_then(known_as).unwrap_or_else(|| self.disc.title.clone())
    }

    pub(super) fn page(&self, link: &Link, clock: &dyn Clock) -> ReviewPage {
        let lit = *link == Link::Live;
        let notice = if lit { self.notice() } else { Some(self.away(link)) };
        let Some(view) = self.view(clock) else { return self.without_a_document(notice, lit) };
        let mut page = ReviewPage {
            job: self.job.clone(),
            number: self.number(),
            list: list(&view),
            sign: sign(&view, lit),
            reads: reads(&view),
            notice,
            body: Body::Wait,
            buttons: self.buttons(&view, lit),
        };
        // A later line leads through the gate, which asks the engine for another document where one is wanted.
        let here = page.list.iter().position(|line| line.now);
        let is_shut = self.waits() || (!lit && self.wish().is_some());
        for (place, line) in page.list.iter_mut().enumerate() {
            line.can_go &= self.sent.is_none() && (Some(place) < here || !is_shut);
        }
        if let Some(sure) = self.second(&view) {
            page.sign.title = sure.question.clone();
            page.reads = sure.question.clone();
            page.body = Body::Sure(sure);
        } else if let Some(open) = self.question() {
            page.body = Body::Question(question(&view, &open));
        } else {
            page.body = Body::Last(last(&view));
        }
        page
    }

    /// The page while it has nothing to show.
    fn without_a_document(&self, notice: Option<Notice>, lit: bool) -> ReviewPage {
        let called = crate::review::at_the_start(&self.disc.title);
        let (small, title) = match self.waits() {
            true => (called, words::SMALL_MOMENT.to_string()),
            false => (String::new(), called),
        };
        let reads = title.clone();
        ReviewPage {
            job: self.job.clone(),
            number: self.number(),
            list: Vec::new(),
            sign: SignText { small, title, line: String::new(), lit },
            reads,
            notice,
            body: Body::Wait,
            buttons: vec![button(text::BUTTON_LATER, Press::Later, false)],
        }
    }

    /// What happened since the last press: what changed on the disc, and after it what went wrong.
    fn notice(&self) -> Option<Notice> {
        let says = |text: String| Notice { text, again: false };
        let one_more = || self.one_more.clone().map(says);
        let unknown = || self.is_unknown().then(|| says(text::UNKNOWN_QUESTION.to_string()));
        let said = match (self.what_changed(), self.notice.clone()) {
            (Some(changed), Some(failed)) => Some(Notice { text: followed_by(&changed, &failed.text), ..failed }),
            (changed, failed) => failed.or(changed.map(says)),
        };
        said.or_else(unknown).or_else(one_more)
    }

    /// Whether the open question has a field of which this app knows no answer: the engine is a newer one.
    fn is_unknown(&self) -> bool {
        let Some(question) = self.question() else { return false };
        let known = with_known_answers(&question);
        let mut fields = question.fields.iter().zip(&known.fields);
        fields.any(|(field, known)| known.choices.is_empty() && !field.choices.is_empty())
    }

    /// Without a connection the page says what the status page would.
    fn away(&self, link: &Link) -> Notice {
        let (title, line) = away_says(link);
        let mut said = if title == words::NAME { line.to_string() } else { followed_by(title, line) };
        said = followed_by(&said, if self.flow.is_some() { text::ANSWERS_KEPT } else { "" }).trim_end().to_string();
        Notice { text: said, again: false }
    }

    /// The second question, while it is open. It is about the answers as the page shows them.
    fn second(&self, view: &View) -> Option<Sure> {
        let what = &self.sure.as_ref()?.what;
        let view = &View { flow: &self.as_shown()?, ..*view };
        match what {
            What::Delete { found, .. } => {
                let (found, came) = found.as_ref().map_or((None, 0), |(found, came)| (Some(found), *came));
                Some(before_deleting(view, found, came))
            }
            What::Replace(id) => {
                let questions = view.flow.questions();
                let mut fields = questions.iter().flat_map(|question| &question.fields);
                Some(before_replacing(view, fields.find(|field| field.id == *id)?))
            }
        }
    }

    /// The buttons, from the left. Without a connection only "Answer later" is on.
    fn buttons(&self, view: &View, lit: bool) -> Vec<ReviewButton> {
        let is_sending = self.sent.is_some();
        let mut buttons = Vec::new();
        if let Some(sure) = self.second(view) {
            let yes = ReviewButton { waits: self.waits(), ..button(sure.yes, Press::Sure(true), false) };
            buttons.push(moment(yes));
            buttons.push(ReviewButton { is_off: is_sending, ..button(sure.no, Press::Sure(false), true) });
        } else {
            let questions = view.flow.questions();
            let is_first = |id: &QuestionId| questions.first().is_some_and(|question| question.id == *id);
            let has_no_way_back = match view.at {
                Step::Question(id) => is_first(id),
                Step::LookItOver => questions.is_empty(),
            };
            let back = ReviewButton { is_off: is_sending, ..button(text::BUTTON_BACK, Press::Back, false) };
            buttons.extend((!has_no_way_back).then_some(back));
            // While the answers delete the copy, the button that sends them says so.
            let is_last = *view.at == Step::LookItOver;
            let deletes = is_last && view.flow.deletes();
            let delete = button(words::BUTTON_DELETE_COPY, Press::Delete, false);
            let delete = ReviewButton { is_off: self.waits(), ..delete };
            buttons.extend(((is_last || has_no_way_back) && !deletes).then_some(delete));
            buttons.push(button(text::BUTTON_LATER, Press::Later, false));
            let main = match is_last {
                true => ReviewButton {
                    is_off: !view.flow.missing().is_empty(),
                    ..button(sends(view.flow), Press::Send, true)
                },
                false => button(text::BUTTON_NEXT, Press::Next, true),
            };
            buttons.push(moment(ReviewButton { waits: self.waits(), ..main }));
        }
        buttons.iter_mut().for_each(|button| button.is_off |= !lit && button.press != Press::Later);
        buttons
    }
}

fn button(label: &'static str, press: Press, main: bool) -> ReviewButton {
    ReviewButton { label, press, main, waits: false, is_off: false }
}

/// A button whose answer is on its way says so, and can't be pressed again.
fn moment(button: ReviewButton) -> ReviewButton {
    match button.waits {
        true => ReviewButton { label: words::SMALL_MOMENT, is_off: true, ..button },
        false => button,
    }
}
