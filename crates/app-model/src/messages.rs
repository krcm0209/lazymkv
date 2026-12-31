//! Windows' messages: which of the engine's are shown, with which words, and when (design part 10, SP-R26 and SP-E83).
//! No clock and no Windows call is here: `Session` hands in what the engine tells, and gives out what is due.
//!
//! A message stands in a corner of the screen, for somebody who does something else. So two about one disc that come
//! within seconds are one, and it has the engine's words without a command.

use lazymkv_core::ipc::{JobSummary, Notification};
use lazymkv_core::job::NotifyEvent;
use lazymkv_platform::tray::fit_units;
use lazymkv_platform::TrayMessage;

use crate::icon::in_one_line;
use crate::picture::asks;
use crate::status::followed_by;
use crate::words;

/// How long a message waits for others about the same job. A disc comes out, and seconds later lazymkv has a question.
pub(crate) const WAIT_MS: u64 = 5000;
/// The room for a title in Windows' own structure, without the NUL that ends it. Windows counts UTF-16 units.
const TITLE_UNITS: usize = 63;
/// The room for a text there.
const TEXT_UNITS: usize = 255;

/// The messages that wait for their time.
#[derive(Debug, Default)]
pub struct Messages {
    /// In the order in which the first text of each came.
    waiting: Vec<Waiting>,
}

/// A message that is not shown yet.
#[derive(Debug)]
struct Waiting {
    /// The job it is about. One about none is never joined with another.
    job: Option<String>,
    /// When it is shown.
    due: u64,
    /// What it says, never empty.
    said: Vec<Said>,
}

/// One message of the engine.
#[derive(Debug)]
struct Said {
    title: String,
    text: String,
    /// What it says of the job, which can be over before the message is shown.
    of: Of,
}

/// What a message of the engine says of its job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    /// The job waits for something.
    Wait,
    /// The job has a question.
    Question,
    /// Something that stays true.
    Fact,
}

impl Messages {
    /// None yet.
    pub fn new() -> Messages {
        Messages::default()
    }

    /// Takes what the engine told at `now_ms`. `windows_on` is the user's switch for Windows' messages at this moment,
    /// and `misses_disc` is whether the job of `notice` needs its disc, which is in no drive.
    pub fn take(&mut self, notice: &Notification, windows_on: bool, misses_disc: bool, now_ms: u64) {
        // The job no longer waits for anything.
        if let (NotifyEvent::Resumed, Some(job)) = (&notice.event, &notice.job_id) {
            self.is_over(job, Of::Wait);
        }
        if !windows_on || !is_shown(&notice.event, misses_disc) {
            return;
        }
        let said = Said::of(notice);
        // Windows shows no message without a text.
        if said.text.trim().is_empty() {
            return;
        }
        let job = &notice.job_id;
        let same = self.waiting.iter_mut().find(|other| job.is_some() && other.job == *job && other.can_grow(now_ms));
        match same {
            Some(other) => other.said.push(said),
            None => {
                let due = now_ms.saturating_add(WAIT_MS);
                self.waiting.push(Waiting { job: job.clone(), due, said: vec![said] });
            }
        }
    }

    /// The messages whose time has come by `now_ms`, each given out once.
    pub fn due(&mut self, now_ms: u64) -> Vec<TrayMessage> {
        self.waiting.extract_if(.., |waiting| waiting.is_due(now_ms)).map(Waiting::message).collect()
    }

    /// When the next one is due. None while none waits.
    pub fn next_due(&self) -> Option<u64> {
        self.waiting.iter().map(|waiting| waiting.due).min()
    }

    /// The app is connected again and heard nothing meanwhile. `jobs` has every job that is not finished. What a
    /// message says of a question or a wait that is over by now is taken back.
    pub fn compare(&mut self, jobs: &[JobSummary]) {
        for waiting in &mut self.waiting {
            let Some(id) = &waiting.job else { continue };
            let job = jobs.iter().find(|job| job.id == *id);
            waiting.said.retain(|said| match said.of {
                Of::Wait => job.is_some_and(|job| job.state.is_waiting()),
                Of::Question => job.is_some_and(asks),
                Of::Fact => true,
            });
        }
        self.waiting.retain(|waiting| !waiting.said.is_empty());
    }

    /// `job` has no open question any more: it was answered, or the job goes on (SP-E100).
    pub fn answered(&mut self, job: &str) {
        self.is_over(job, Of::Question);
    }

    /// What messages say of `job` with `of` is over, and would be wrong by the time they are shown.
    fn is_over(&mut self, job: &str, of: Of) {
        for waiting in self.waiting.iter_mut().filter(|waiting| waiting.job.as_deref() == Some(job)) {
            waiting.said.retain(|said| said.of != of);
        }
        self.waiting.retain(|waiting| !waiting.said.is_empty());
    }
}

impl Waiting {
    /// Whether another text may join it at `now_ms`: up to the last moment of its time, and not when the PC's clock was
    /// set back. The caller has whole seconds, so a text that comes 4.1 seconds after the first can read as five.
    fn can_grow(&self, now_ms: u64) -> bool {
        now_ms == self.due || !self.is_due(now_ms)
    }

    /// Whether its time has come. That is so too when it would wait longer than any message does: the PC's clock was
    /// set back meanwhile.
    fn is_due(&self, now_ms: u64) -> bool {
        now_ms >= self.due || self.due - now_ms > WAIT_MS
    }

    /// The message for Windows: all texts in their order, the same one only once, under the last title. The engine
    /// knows a disc better from one message to the next.
    fn message(self) -> TrayMessage {
        let mut title = String::new();
        let mut texts: Vec<String> = Vec::new();
        for said in self.said {
            title = said.title;
            if !texts.contains(&said.text) {
                texts.push(said.text);
            }
        }
        let text = texts.into_iter().reduce(|text, next| followed_by(&text, &next)).unwrap_or_default();
        TrayMessage {
            title: fit_words(&in_one_line(&title), TITLE_UNITS),
            text: fit_words(&text, TEXT_UNITS),
            tag: self.job.unwrap_or_default(),
        }
    }
}

impl Said {
    /// The words of `notice`: its parts, which hold no command. An engine from before the parts sends only the whole
    /// text.
    fn of(notice: &Notification) -> Said {
        let (title, text) = match &notice.plain {
            Some(plain) => (plain.about.as_str(), &plain.said),
            None => (notice.title.as_deref().unwrap_or(words::NAME), &notice.message),
        };
        let of = match notice.event {
            NotifyEvent::Waiting { .. } => Of::Wait,
            NotifyEvent::NeedsReview { .. } => Of::Question,
            _ => Of::Fact,
        };
        Said { title: title.into(), text: text.clone(), of }
    }
}

/// Whether Windows shows a message for `event`, with `misses_disc` as in [`Messages::take`]. Without a `_`, so that a
/// new event gets an answer here.
fn is_shown(event: &NotifyEvent, misses_disc: bool) -> bool {
    match event {
        NotifyEvent::DiscDone
        | NotifyEvent::AlreadyRipped
        | NotifyEvent::Filed
        | NotifyEvent::NeedsReview { .. }
        | NotifyEvent::Waiting { .. }
        | NotifyEvent::Failed { .. }
        | NotifyEvent::EjectFailed
        | NotifyEvent::FoldersClosed { .. }
        | NotifyEvent::Test
        | NotifyEvent::NewQuestion
        | NotifyEvent::EngineRestarted
        | NotifyEvent::NewVersion { .. } => true,
        // What the job waited for is there again. Nobody has to do anything (SP-R26), unless the disc was taken out
        // meanwhile: then the job goes on only once it is put in again (SP-E95).
        NotifyEvent::Resumed => misses_disc,
    }
}

/// `text` in at most `units` UTF-16 units: whole when it fits, else cut after a word, with "…" behind it. A first word
/// that is longer than all the room is cut after a letter.
fn fit_words(text: &str, units: usize) -> String {
    let cut = fit_units(text, units);
    let Some(kept) = cut.strip_suffix('…').filter(|_| cut != text) else {
        return cut;
    };
    // The room can end exactly where a word does.
    let ends_a_word = text[kept.len()..].starts_with(char::is_whitespace);
    let end = if ends_a_word { Some(kept.len()) } else { kept.rfind(char::is_whitespace) };
    match end.map(|end| kept[..end].trim_end()) {
        Some(whole) if !whole.is_empty() => format!("{whole}…"),
        _ => cut,
    }
}

#[cfg(test)]
mod tests {
    use lazymkv_core::ipc::Plain;
    use lazymkv_core::job::{FailureClass, NotifyEvent, WaitReason};
    use lazymkv_core::review::ReviewReason;

    use super::*;
    use crate::samples::{HARBOUR, KETTLES, LIGHTHOUSE};

    const OUT: &str = "The disc is out. You can put in the next one.";
    const ASKED: &str = "More than one title on the disc could be the movie.";
    const NO_ROOM: &str = "There is not enough free space. Free some, and I go on by myself.";

    /// A message as the engine sends it: its whole text has a command to type, its parts have none.
    fn notice(event: NotifyEvent, job: Option<&str>, about: &str, said: &str) -> Notification {
        Notification {
            event,
            job_id: job.map(str::to_string),
            fingerprint: None,
            title: job.map(|_| about.to_string()),
            drive: None,
            message: format!("{about}: {said} Type: lazymkvctl review {}", job.unwrap_or("nothing")),
            time: 0,
            plain: Some(Plain { about: about.into(), said: said.into(), details: Some("a line of a tool".into()) }),
        }
    }

    fn disc_done(job: &str, title: &str) -> Notification {
        notice(NotifyEvent::DiscDone, Some(job), title, OUT)
    }

    fn needs_review(job: &str, title: &str) -> Notification {
        let event = NotifyEvent::NeedsReview { reasons: vec![ReviewReason::MultipleFeatures] };
        notice(event, Some(job), title, ASKED)
    }

    fn waiting(job: &str, title: &str) -> Notification {
        notice(NotifyEvent::Waiting { reason: WaitReason::Space }, Some(job), title, NO_ROOM)
    }

    fn resumed(job: &str, title: &str) -> Notification {
        notice(NotifyEvent::Resumed, Some(job), title, "I am going on again.")
    }

    fn message(title: &str, text: &str, tag: &str) -> TrayMessage {
        TrayMessage { title: title.into(), text: text.into(), tag: tag.into() }
    }

    /// All that is ever shown of `notices`, which come at once.
    fn shown(notices: &[Notification]) -> Vec<TrayMessage> {
        let mut messages = Messages::new();
        for notice in notices {
            messages.take(notice, true, false, 0);
        }
        messages.due(WAIT_MS)
    }

    /// Whether the message of `event` is shown while the job misses no disc. A new event of the engine stops the build
    /// here until it has an answer.
    fn is_wanted(event: &NotifyEvent) -> bool {
        match event {
            NotifyEvent::DiscDone
            | NotifyEvent::AlreadyRipped
            | NotifyEvent::Filed
            | NotifyEvent::NeedsReview { .. }
            | NotifyEvent::Waiting { .. }
            | NotifyEvent::Failed { .. }
            | NotifyEvent::EjectFailed
            | NotifyEvent::FoldersClosed { .. }
            | NotifyEvent::Test
            | NotifyEvent::NewQuestion
            | NotifyEvent::EngineRestarted
            | NotifyEvent::NewVersion { .. } => true,
            NotifyEvent::Resumed => false,
        }
    }

    /// SP-R26 and SP-E83.
    #[test]
    fn which_events_are_shown() {
        let events = [
            NotifyEvent::DiscDone,
            NotifyEvent::AlreadyRipped,
            NotifyEvent::Filed,
            NotifyEvent::NeedsReview { reasons: vec![ReviewReason::MultipleFeatures] },
            NotifyEvent::Waiting { reason: WaitReason::Space },
            NotifyEvent::Resumed,
            NotifyEvent::Failed { class: FailureClass::Unknown },
            NotifyEvent::EjectFailed,
            NotifyEvent::FoldersClosed { folders: vec!["movies_root".into()] },
            NotifyEvent::Test,
            NotifyEvent::NewQuestion,
            NotifyEvent::EngineRestarted,
            NotifyEvent::NewVersion { version: "0.2.0".into() },
        ];
        for event in events {
            let expected: &[TrayMessage] =
                if is_wanted(&event) { &[message(LIGHTHOUSE, "It is said.", "a")] } else { &[] };
            assert_eq!(shown(&[notice(event.clone(), Some("a"), LIGHTHOUSE, "It is said.")]), expected, "{event:?}");
        }
    }

    /// The switch counts in the moment in which the message comes.
    #[test]
    fn switched_off_shows_nothing() {
        let mut messages = Messages::new();
        messages.take(&disc_done("a", LIGHTHOUSE), false, false, 0);
        assert_eq!(messages.next_due(), None);
        messages.take(&disc_done("b", KETTLES), true, false, 1000);
        messages.take(&needs_review("b", KETTLES), false, false, 2000);
        assert_eq!(messages.due(60_000), [message(KETTLES, OUT, "b")]);
    }

    /// SP-R26: the disc comes out, and seconds later the question is there.
    #[test]
    fn two_for_one_job_become_one() {
        let mut messages = Messages::new();
        messages.take(&disc_done("a", "The disc in drive E"), true, false, 10_000);
        assert_eq!(messages.next_due(), Some(15_000));
        messages.take(&needs_review("a", LIGHTHOUSE), true, false, 14_000);
        // The time counts from the first one.
        assert_eq!(messages.next_due(), Some(15_000));
        assert_eq!(messages.due(14_999), []);
        let both = "The disc is out. You can put in the next one. More than one title on the disc could be the movie.";
        assert_eq!(messages.due(15_000), [message(LIGHTHOUSE, both, "a")]);
        assert_eq!((messages.due(60_000), messages.next_due()), (vec![], None));
    }

    #[test]
    fn two_jobs_stay_two() {
        let mut messages = Messages::new();
        messages.take(&disc_done("a", LIGHTHOUSE), true, false, 0);
        messages.take(&disc_done("b", KETTLES), true, false, 2000);
        messages.take(&needs_review("a", LIGHTHOUSE), true, false, 3000);
        assert_eq!(messages.due(5000), [message(LIGHTHOUSE, &format!("{OUT} {ASKED}"), "a")]);
        assert_eq!(messages.next_due(), Some(7000));
        assert_eq!(messages.due(7000), [message(KETTLES, OUT, "b")]);
    }

    /// Also when nobody has asked for the first one yet.
    #[test]
    fn six_seconds_apart_stay_two() {
        let mut messages = Messages::new();
        messages.take(&disc_done("a", LIGHTHOUSE), true, false, 0);
        messages.take(&needs_review("a", LIGHTHOUSE), true, false, 6000);
        assert_eq!(messages.due(6000), [message(LIGHTHOUSE, OUT, "a")]);
        assert_eq!(messages.due(11_000), [message(LIGHTHOUSE, ASKED, "a")]);
    }

    #[test]
    fn the_same_text_is_said_once() {
        let twice = [waiting("a", LIGHTHOUSE), waiting("a", LIGHTHOUSE)];
        assert_eq!(shown(&twice), [message(LIGHTHOUSE, NO_ROOM, "a")]);
    }

    /// A message about no disc has nothing in common with the next one, and no place to lead to.
    #[test]
    fn the_tag_is_the_job() {
        let restarted = "lazymkv stopped by itself and was started again.";
        let news = "lazymkv 0.2.0 is out. You have 0.1.0.";
        let notices = [
            needs_review("a", LIGHTHOUSE),
            notice(NotifyEvent::EngineRestarted, None, "lazymkv", restarted),
            notice(NotifyEvent::NewVersion { version: "0.2.0".into() }, None, "lazymkv", news),
        ];
        let expected =
            [message(LIGHTHOUSE, ASKED, "a"), message("lazymkv", restarted, ""), message("lazymkv", news, "")];
        assert_eq!(shown(&notices), expected);
    }

    /// The whole text has a command in it, and is shown only when an engine from before the parts sends nothing else.
    #[test]
    fn a_message_without_parts_is_shown_as_it_is() {
        let old = |job: Option<&str>| Notification { plain: None, ..notice(NotifyEvent::DiscDone, job, HARBOUR, OUT) };
        assert_eq!(shown(&[old(Some("a"))]), [message(HARBOUR, &old(Some("a")).message, "a")]);
        assert_eq!(shown(&[old(None)]), [message("lazymkv", &old(None).message, "")]);
    }

    /// Windows would show no message at all.
    #[test]
    fn a_message_that_says_nothing_is_none() {
        let empty = notice(NotifyEvent::NewQuestion, None, "lazymkv", " ");
        assert_eq!(shown(&[Notification { message: String::new(), ..empty }]), []);
    }

    /// The lengths are those of Windows' own structure: 63 for the title and 255 for the text.
    #[test]
    fn long_texts_are_cut_at_a_word() {
        let words = |count: usize| vec!["kettles"; count].join(" ");
        // Eight words with their spaces are 63 letters.
        assert_eq!(shown(&[disc_done("a", &words(8))])[0].title, words(8));
        assert_eq!(shown(&[disc_done("a", &words(9))])[0].title, format!("{}…", words(7)));
        let text = |said: &str| shown(&[notice(NotifyEvent::DiscDone, Some("a"), KETTLES, said)]).remove(0).text;
        assert_eq!(text(&words(32)), words(32)); // 255
        assert_eq!(text(&words(33)), format!("{}…", words(31)));
        // The first word that is left out may begin exactly where the room ends.
        assert_eq!(text(&format!("{} {}", "k".repeat(254), words(2))), format!("{}…", "k".repeat(254)));
        // A clapper takes two units.
        let clappers = "🎬".repeat(20);
        assert_eq!(shown(&[disc_done("a", &format!("{clappers} {clappers}"))])[0].title, format!("{clappers}…"));
        // One word that is longer than all the room.
        assert_eq!(text(&"k".repeat(300)), format!("{}…", "k".repeat(254)));
    }

    /// The disc's name can have them.
    #[test]
    fn a_title_is_one_line() {
        assert_eq!(shown(&[disc_done("a", "Seven\nQuiet\tKettles")])[0].title, KETTLES);
    }

    /// It would come seconds after the engine went on, and send somebody to a PC that needs nothing.
    #[test]
    fn a_wait_that_is_over_is_not_shown_any_more() {
        assert_eq!(shown(&[waiting("a", LIGHTHOUSE), resumed("a", LIGHTHOUSE)]), []);
        let (out, waits) = (disc_done("a", LIGHTHOUSE), waiting("a", LIGHTHOUSE));
        let others = [out, waits, waiting("b", KETTLES), resumed("a", LIGHTHOUSE)];
        assert_eq!(shown(&others), [message(LIGHTHOUSE, OUT, "a"), message(KETTLES, NO_ROOM, "b")]);
        let again = [waiting("a", LIGHTHOUSE), resumed("a", LIGHTHOUSE), waiting("a", LIGHTHOUSE)];
        assert_eq!(shown(&again), [message(LIGHTHOUSE, NO_ROOM, "a")]);
    }

    /// SP-E100.
    #[test]
    fn an_answer_leaves_the_question_of_another_job_alone() {
        let mut messages = Messages::new();
        messages.take(&needs_review("a", LIGHTHOUSE), true, false, 0);
        messages.take(&needs_review("b", KETTLES), true, false, 0);
        messages.answered("a");
        assert_eq!(messages.due(WAIT_MS), [message(KETTLES, ASKED, "b")]);
    }

    /// Windows corrects its clock now and then, also by hours.
    #[test]
    fn a_clock_that_was_set_back_holds_nothing_up() {
        let mut messages = Messages::new();
        messages.take(&disc_done("a", LIGHTHOUSE), true, false, 7_200_000);
        assert_eq!(messages.due(3_600_000), [message(LIGHTHOUSE, OUT, "a")]);
    }
}
