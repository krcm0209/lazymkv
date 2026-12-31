//! The card "Waiting for you": every job and disc that goes on only when somebody does something, the settings that are
//! wrong, the checks that failed, and a new question that came with an update (design 8.1, SP-R20, SP-R29, SP-R30 and
//! SP-E81). The oldest is first, since it has waited longest. No other card has the pink frame.

use std::collections::BTreeSet;

use lazymkv_core::check_text::check_text;
use lazymkv_core::ipc::{DiscPlace, DiscWaiting, DriveState, SelfTestCheck};
use lazymkv_core::job::{reduce, wait_reason, Event, FailureClass, State, WaitReason};
use lazymkv_core::keep::{Keep, News};
use lazymkv_core::settings::SettingsProblem;

use super::cards::{text, with_a_large_letter};
use super::sign::waiting_for;
use super::{
    copied_before, is_earlier_try, job_of, title_with_episodes, visible, was_stopped, waits_for, Body, Card, Entry,
    NoTime, Now, PageButton, Pending, Press, View,
};
use crate::checks::title_of_problem;
use crate::picture::{asks, needs_disc, Aside, AsideKind, KnownJob, Picture};
use crate::words;

/// The key of the entry about a new question on what to keep.
const KEEP_NEWS: &str = "keep news";

pub(super) fn card(view: &View) -> Card {
    let entries = entries(view);
    if entries.is_empty() {
        return text("waiting", words::CARD_WAITING, &[words::WAITING_NONE], None);
    }
    let is_asked = view.picture.jobs().any(|job| asks(&job.summary));
    let all_stopped =
        view.set_up_open() || !view.overview.discs_waiting.is_empty() || !view.overview.problems.is_empty();
    // "This one" has to be a disc, and the new question is the last entry above the line (SP-E89).
    let below_a_disc = entries.last().is_none_or(|entry| entry.key != KEEP_NEWS);
    let below = (is_asked && !all_stopped && below_a_disc).then(|| words::WAITING_BELOW.into());
    // Nothing in it needs the user while each entry is an answered disc or an earlier try (SP-E102, SP-E103).
    let calls = entries.iter().any(|entry| entry.calls);
    Card { id: "waiting", heading: words::CARD_WAITING.into(), calls, body: Body::Entries { entries, below } }
}

/// What the entry with the button for `press` calls its disc, None where no entry has that button.
pub(super) fn title_beside(press: &Press, picture: &Picture) -> Option<String> {
    let has_it = |entry: &Entry| entry.buttons.iter().any(|button| button.press == *press);
    // Neither the time nor what waits for an answer changes a title.
    let (pending, clock) = (BTreeSet::new(), Now { clock: &NoTime, unix: 0 });
    let view = View { picture, overview: picture.overview()?, pending: Pending(&pending), clock };
    entries(&view).into_iter().find(has_it).map(|entry| entry.title)
}

/// All that waits, as the card shows it.
fn entries(view: &View) -> Vec<Entry> {
    all(view).into_iter().map(|waiting| waiting.entry).collect()
}

/// The title of the first entry that is for a person to act on, as the card shows it, and the job of its disc. The icon
/// calls for it, so it calls for nothing that is not in the card.
pub(super) fn needs_you<'a>(view: &View<'a>) -> Option<(String, Option<&'a KnownJob>)> {
    let first = all(view).into_iter().find(|waiting| waiting.needs_you);
    first.map(|Waiting { entry, job, .. }| (entry.title, job))
}

/// An entry of the card.
struct Waiting<'a> {
    entry: Entry,
    /// The job of its disc, where the engine told of one.
    job: Option<&'a KnownJob>,
    /// Nothing goes on with it until a person does something. Else it goes on by itself, or nothing is left to do.
    needs_you: bool,
}

fn all<'a>(view: &View<'a>) -> Vec<Waiting<'a>> {
    let picture = view.picture;
    let jobs = picture.jobs().filter_map(|job| {
        let (entry, needs_you) = of_job(view, job)?;
        Some((job.summary.created_unix, Waiting { entry, job: Some(job), needs_you }))
    });
    let asides = picture.aside().iter().map(|aside| {
        let job = aside.job.as_ref().and_then(|id| job_of(picture, id));
        let (entry, needs_you) = of_aside(view, aside);
        (aside.at, Waiting { entry, job, needs_you })
    });
    let mut told: Vec<(u64, Waiting)> = jobs.chain(asides).collect();
    told.sort_by_key(|(since, _)| *since);
    let discs = view.overview.discs_waiting.iter().map(|disc| of_disc(view, disc));
    let without_a_job = discs.chain(settings(view)).chain(checks(view));
    let without_a_job = without_a_job.map(|entry| Waiting { entry, job: None, needs_you: true });
    let mut all = told_apart(told.into_iter().map(|(_, waiting)| waiting).chain(without_a_job).collect());
    let question = new_question(view, &all);
    // No disc waits for it (SP-E82).
    all.extend(question.map(|entry| Waiting { entry, job: None, needs_you: false }));
    all
}

/// The same entries with titles that differ. Discs of one show have the same title, so where several of them wait each
/// is called by its episodes too (SP-E52). Where the engine names none, they stay equal.
fn told_apart(mut told: Vec<Waiting>) -> Vec<Waiting> {
    let titles: Vec<String> = told.iter().map(|waiting| waiting.entry.title.clone()).collect();
    let is_shared = |title: &str| titles.iter().filter(|other| *other == title).count() > 1;
    for Waiting { entry, job, .. } in &mut told {
        if let Some(longer) = job.filter(|_| is_shared(&entry.title)).and_then(title_with_episodes) {
            entry.title = longer.to_owned();
        }
    }
    told
}

/// The entry of a job and whether it needs somebody. None for a job of which the card says nothing.
fn of_job<'a>(view: &View<'a>, job: &'a KnownJob) -> Option<(Entry, bool)> {
    if job.summary.disc == Some(DiscPlace::InLine) {
        // The user has put it in again, and the job goes on by itself when its turn comes (SP-E80).
        return None;
    }
    let id = &job.summary.id;
    let button = |label, press: Press, main| view.pending.button(label, press, main);
    let (told, details) = told_by_engine(job);
    let (own_words, buttons, needs_you) = match &job.summary.state {
        // The engine has the answer, and goes on by itself when the work before it is done (SP-E85).
        State::NeedsReview { .. } if !asks(&job.summary) => {
            let entry = entry(id.clone(), view.title(job), words::ANSWERED.into(), Vec::new());
            return Some((Entry { calls: false, ..entry }, false));
        }
        // The younger job tells of the disc. Only what this one copied is left to do away with (SP-E103).
        State::Failed { .. } if is_earlier_try(job, view.picture) => {
            let delete = button(words::BUTTON_DELETE_COPY, Press::DeleteCopy(id.clone()), false);
            let entry = entry(id.clone(), view.title(job), words::EARLIER_TRY.into(), vec![delete]);
            return Some((Entry { calls: false, ..entry }, false));
        }
        State::NeedsReview { .. } => {
            let answer = button(words::BUTTON_ANSWER, Press::Answer(id.clone()), true);
            (waiting_for(words::WAITS_FOR_ANSWERS), vec![answer], true)
        }
        State::Failed { class, .. } => {
            let own_words = if was_stopped(job) { words::LINE_STOPPED } else { words::LINE_NOT_COPIED };
            let mut said = told.unwrap_or(own_words).to_string();
            let capable = *class != FailureClass::DriveIncapable;
            // The engine's sentence then asks for the disc itself (SP-E87).
            let disc_missing = needs_disc(&job.summary.state) && !view.picture.disc_in(job);
            // Without its disc the engine lets it go when its turn comes (SP-E68).
            let waits_its_turn = job.waits_its_turn && !disc_missing;
            if waits_its_turn {
                said = followed_by(&said, words::WAITING_FOR_TURN);
            }
            let again = button(words::BUTTON_TRY_AGAIN, Press::TryAgain(id.clone()), true);
            // The engine deletes a job that stands in its line too, and takes it out of there.
            let delete = button(words::BUTTON_DELETE_COPY, Press::DeleteCopy(id.clone()), false);
            let can_try = capable && !disc_missing && !waits_its_turn;
            let buttons = can_try.then_some(again).into_iter().chain([delete]).collect();
            return Some((Entry { details, ..entry(id.clone(), view.title(job), said, buttons) }, !waits_its_turn));
        }
        // The engine refuses every press on a disc that is not there.
        state if state.is_disc_phase() && !view.picture.disc_in(job) => {
            return Some((entry(id.clone(), view.title(job), words::WAITING_FOR_DISC.into(), Vec::new()), true));
        }
        state => {
            let reason = wait_reason(state)?;
            let again = button(words::BUTTON_TRY_AGAIN, Press::TryAgain(id.clone()), true);
            (waiting_for(waits_for(job, reason)), vec![again], !comes_by_itself(reason))
        }
    };
    let said = told.map_or(own_words, str::to_string);
    Some((Entry { details, ..entry(id.clone(), view.title(job), said, buttons) }, needs_you))
}

/// Whether what a job waits for is there again some time without anybody.
fn comes_by_itself(reason: WaitReason) -> bool {
    match reason {
        WaitReason::Share | WaitReason::Network | WaitReason::Lookup => true,
        WaitReason::Space | WaitReason::Makemkv | WaitReason::Tool | WaitReason::Answers => false,
    }
}

/// What the engine says of `job`, and the technical details. The whole text, which has a command to type and the
/// details in it, is taken only from an engine that is older than the message in parts.
fn told_by_engine(job: &KnownJob) -> (Option<&str>, Option<String>) {
    match &job.summary.plain {
        Some(plain) => (visible(Some(&plain.said)), visible(plain.details.as_deref()).map(str::to_string)),
        None => (visible(job.summary.sentence.as_deref()), None),
    }
}

/// Two sentences in a row.
pub(crate) fn followed_by(first: &str, second: &str) -> String {
    format!("{} {second}", with_its_end(first))
}

/// `sentence` with a full stop, unless it has an end already. The engine's own does not always have one.
fn with_its_end(sentence: &str) -> String {
    let sentence = sentence.trim_end();
    let stop = if sentence.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{sentence}{stop}")
}

fn entry(key: String, title: &str, said: String, buttons: Vec<PageButton>) -> Entry {
    Entry { key, title: title.into(), said, details: None, buttons, calls: true }
}

/// The entry of a disc that no job's state tells of, and whether it needs somebody. It stays until the next disc comes
/// into the drive, which can take weeks, so it needs somebody only while something has to be done.
fn of_aside<'a>(view: &View<'a>, aside: &'a Aside) -> (Entry, bool) {
    let own_words = match aside.kind {
        AsideKind::CopiedBefore => copied_before(aside.job.as_ref().and_then(|id| job_of(view.picture, id))).0,
        AsideKind::NotCopied => words::LINE_NOT_TAKEN,
        AsideKind::ByHand => words::LINE_BY_HAND,
    };
    let said = visible(Some(&aside.said)).unwrap_or(own_words);
    let said = if aside.copy_again_asked { words::WAITING_FOR_COPY } else { said };
    let job = aside.job.as_ref().filter(|_| aside.kind == AsideKind::CopiedBefore && !aside.copy_again_asked);
    // The engine tells of its last jobs only. One that is not among them was filed long ago: a deleted one has taken
    // its message with it (SP-E30).
    let can_again = |id: &&String| {
        let known = view.picture.jobs().find(|job| job.summary.id == **id);
        known.is_none_or(|job| reduce(&job.summary.state, &Event::RipAgain).is_ok())
    };
    let again = |id: &String| view.pending.button(words::BUTTON_COPY_AGAIN, Press::CopyAgain(id.clone()), false);
    let buttons = job.filter(can_again).map(again).into_iter().collect();
    let needs_you = match aside.kind {
        AsideKind::ByHand => true,
        // It has come out, and "Copy it again" is an offer. Once that was pressed it has to be put in again (SP-E91).
        AsideKind::CopiedBefore => aside.copy_again_asked,
        // It has to be taken out.
        AsideKind::NotCopied => view.drive(&aside.drive).is_some_and(|drive| drive.state != DriveState::Empty),
    };
    let details = visible(aside.details.as_deref()).map(str::to_string);
    let entry = entry(key_of_aside(&aside.drive), view.title_of_aside(aside), said.into(), buttons);
    (Entry { details, ..entry }, needs_you)
}

/// The key of the entry about a disc in `drive` that no job's state tells of.
pub(super) fn key_of_aside(drive: &str) -> String {
    format!("disc {drive}")
}

/// The key of the entry about a disc in `drive` that waits before it gets a job.
pub(super) fn key_of_waiting(drive: &str) -> String {
    format!("waiting {drive}")
}

/// The entry of a disc that waits before it gets a job.
fn of_disc(view: &View, disc: &DiscWaiting) -> Entry {
    let label = disc.label.as_deref().filter(|label| !label.trim().is_empty());
    let open = !view.overview.keep_open.is_empty();
    let answer = open.then(|| view.pending.button(words::BUTTON_ANSWER, Press::AnswerKeep, true));
    let own_words = if open { words::WAITS_FOR_ANSWERS } else { words::WAITS_FOR_SETTING };
    let said = as_a_sentence(&disc.reason).unwrap_or_else(|| waiting_for(own_words));
    entry(key_of_waiting(&disc.drive), label.unwrap_or(words::YOUR_DISC), said, answer.into_iter().collect())
}

/// The new question on what to keep that came with an update, for as long as the engine tells of it and nobody has
/// answered it (SP-E81). No disc waits for it. `others` are the entries above it.
fn new_question(view: &View, others: &[Waiting]) -> Option<Entry> {
    view.overview.keep_news.as_ref()?;
    let said = match view.overview.settings.keep.as_ref().and_then(Keep::news)? {
        news @ News::Extras => news.said(),
        // There is nothing to answer, so the entry would never go.
        News::ExtrasByEverything => return None,
    };
    // One sheet has all the questions on what to keep, so one button for it is enough.
    let mut buttons = others.iter().flat_map(|waiting| &waiting.entry.buttons);
    let has_it = buttons.any(|button| button.press == Press::AnswerKeep);
    let answer = (!has_it).then(|| view.pending.button(words::BUTTON_ANSWER, Press::AnswerKeep, true));
    Some(entry(KEEP_NEWS.into(), words::KEEP_NEWS_TITLE, said.into(), answer.into_iter().collect()))
}

/// The settings that are wrong. They have no button until the app has a page for them.
fn settings(view: &View) -> Vec<Entry> {
    let problems = &view.overview.problems;
    let entry_of = |(at, problem): (usize, &SettingsProblem)| {
        let said = as_a_sentence(&problem.problem)?;
        // Only what else is wrong with the same setting gets a number.
        let key = match problems[..at].iter().filter(|other| other.key == problem.key).count() {
            0 => format!("setting {}", problem.key),
            before => format!("setting {} {}", problem.key, before + 1),
        };
        Some(entry(key, words::A_SETTING, said, Vec::new()))
    };
    problems.iter().enumerate().filter_map(entry_of).collect()
}

/// `text` with a large first letter and a full stop. The engine writes a reason as the end of a longer sentence. Its
/// own name and that of a setting stay as they are. None for an empty one.
fn as_a_sentence(text: &str) -> Option<String> {
    let first = text.split_whitespace().next()?;
    let a_name = first == words::NAME || first.contains('_');
    let text = with_its_end(text.trim_start());
    Some(if a_name { text } else { with_a_large_letter(&text) })
}

/// The rows of the last check that need somebody. Several that would read the same are one entry, whose button then
/// makes the whole check again.
fn checks(view: &View) -> Vec<Entry> {
    let mut found: Vec<(&SelfTestCheck, &str, String, bool)> = Vec::new();
    for check in &view.overview.selftest.checks {
        let Some(title) = title_of_problem(check) else { continue };
        let said = check_text(check);
        match found.iter_mut().find(|(_, other, text, _)| *other == title && *text == said) {
            Some((.., several)) => *several = true,
            None => found.push((check, title, said, false)),
        }
    }
    let entry_of = |(check, title, said, several): (&SelfTestCheck, &str, String, bool)| {
        let press = Press::CheckAgain((!several).then(|| check.name.clone()));
        let again = view.pending.button(words::BUTTON_CHECK_AGAIN, press, true);
        entry(format!("check {}", check.name), title, said, vec![again])
    };
    found.into_iter().map(entry_of).collect()
}
