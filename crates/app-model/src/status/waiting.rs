//! The card "Waiting for you": every job and disc that goes on only when somebody does something, the settings that are
//! wrong, the checks that failed, and a new question that came with an update (design 8.1, SP-R20, SP-R29, SP-R30 and
//! SP-E81). The oldest is first, since it has waited longest. It is the only card with the pink frame.

use std::collections::BTreeSet;

use lazymkv_core::check_text::check_text;
use lazymkv_core::ipc::{DiscPlace, DiscWaiting, SelfTestCheck};
use lazymkv_core::job::{reduce, wait_reason, Event, FailureClass, State};
use lazymkv_core::keep::{Keep, News};
use lazymkv_core::settings::SettingsProblem;

use super::cards::{text, with_a_large_letter};
use super::sign::waiting_for;
use super::{
    copied_before, job_of, title_with_episodes, visible, was_stopped, waits_for, Body, Card, Entry, NoTime, Now,
    PageButton, Pending, Press, View,
};
use crate::checks::title_of_problem;
use crate::picture::{needs_disc, Aside, AsideKind, KnownJob, Picture};
use crate::words;

pub(super) fn card(view: &View) -> Card {
    let entries = entries(view);
    if entries.is_empty() {
        return text("waiting", words::CARD_WAITING, &[words::WAITING_NONE], None);
    }
    let held = view.picture.jobs().any(|job| matches!(job.summary.state, State::NeedsReview { .. }));
    let all_stopped =
        view.set_up_open() || !view.overview.discs_waiting.is_empty() || !view.overview.problems.is_empty();
    let below = (held && !all_stopped).then(|| words::WAITING_BELOW.into());
    Card { id: "waiting", heading: words::CARD_WAITING.into(), calls: true, body: Body::Entries { entries, below } }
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
    let picture = view.picture;
    let jobs = picture.jobs().filter_map(|job| Some((job.summary.created_unix, of_job(view, job)?, Some(job))));
    let asides = picture.aside().iter().map(|aside| {
        let job = aside.job.as_ref().and_then(|id| job_of(picture, id));
        (aside.at, of_aside(view, aside), job)
    });
    let mut told: Vec<(u64, Entry, Option<&KnownJob>)> = jobs.chain(asides).collect();
    told.sort_by_key(|(since, ..)| *since);
    let discs = view.overview.discs_waiting.iter().map(|disc| of_disc(view, disc));
    let without_a_job = discs.chain(settings(view)).chain(checks(view)).map(|entry| (entry, None));
    let mut entries = told_apart(told.into_iter().map(|(_, entry, job)| (entry, job)).chain(without_a_job).collect());
    let question = new_question(view, &entries);
    entries.extend(question);
    entries
}

/// The entries, which come with the job of their disc where the engine told of one. Discs of one show have the same
/// title, so where several of them wait each is called by its episodes too (SP-E52). Where the engine names none, they
/// stay equal.
fn told_apart(told: Vec<(Entry, Option<&KnownJob>)>) -> Vec<Entry> {
    let titles: Vec<String> = told.iter().map(|(entry, _)| entry.title.clone()).collect();
    let is_shared = |title: &str| titles.iter().filter(|other| *other == title).count() > 1;
    let called = |(entry, job): (Entry, Option<&KnownJob>)| {
        let longer = job.filter(|_| is_shared(&entry.title)).and_then(title_with_episodes);
        Entry { title: longer.map_or(entry.title, str::to_owned), ..entry }
    };
    told.into_iter().map(called).collect()
}

/// The entry of a job, None for one that needs nobody.
fn of_job<'a>(view: &View<'a>, job: &'a KnownJob) -> Option<Entry> {
    if job.summary.disc == Some(DiscPlace::InLine) {
        // The user has put it in again, and the job goes on by itself when its turn comes (SP-E80).
        return None;
    }
    let id = &job.summary.id;
    let button = |label, press: Press, main| view.pending.button(label, press, main);
    let (told, details) = told_by_engine(job);
    let (own_words, buttons) = match &job.summary.state {
        State::NeedsReview { .. } => {
            let answer = button(words::BUTTON_ANSWER, Press::Answer(id.clone()), true);
            (waiting_for(words::WAITS_FOR_ANSWERS), vec![answer])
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
            return Some(Entry { details, ..entry(id.clone(), view.title(job), said, buttons) });
        }
        // The engine refuses every press on a disc that is not there.
        state if state.is_disc_phase() && !view.picture.disc_in(job) => {
            return Some(entry(id.clone(), view.title(job), words::WAITING_FOR_DISC.into(), Vec::new()));
        }
        state => {
            let own_words = waiting_for(waits_for(wait_reason(state)?));
            (own_words, vec![button(words::BUTTON_TRY_AGAIN, Press::TryAgain(id.clone()), true)])
        }
    };
    let said = told.map_or(own_words, str::to_string);
    Some(Entry { details, ..entry(id.clone(), view.title(job), said, buttons) })
}

/// What the engine says of `job`, and the technical details. The whole text, which has a command to type and the
/// details in it, is taken only from an engine that is older than the message in parts.
fn told_by_engine(job: &KnownJob) -> (Option<&str>, Option<String>) {
    match &job.summary.plain {
        Some(plain) => (visible(Some(&plain.said)), visible(plain.details.as_deref()).map(str::to_string)),
        None => (visible(job.summary.sentence.as_deref()), None),
    }
}

/// Two sentences in a row. The engine's own does not always end with a full stop.
pub(super) fn followed_by(first: &str, second: &str) -> String {
    let first = first.trim_end();
    let stop = if first.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{first}{stop} {second}")
}

fn entry(key: String, title: &str, said: String, buttons: Vec<PageButton>) -> Entry {
    Entry { key, title: title.into(), said, details: None, buttons }
}

/// The entry of a disc that no job's state tells of.
fn of_aside<'a>(view: &View<'a>, aside: &'a Aside) -> Entry {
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
    let details = visible(aside.details.as_deref()).map(str::to_string);
    Entry { details, ..entry(key_of_aside(&aside.drive), view.title_of_aside(aside), said.into(), buttons) }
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
fn new_question(view: &View, others: &[Entry]) -> Option<Entry> {
    view.overview.keep_news.as_ref()?;
    let said = match view.overview.settings.keep.as_ref().and_then(Keep::news)? {
        news @ News::Extras => news.said(),
        // There is nothing to answer, so the entry would never go.
        News::ExtrasByEverything => return None,
    };
    // One sheet has all the questions on what to keep, so one button for it is enough.
    let has_it = others.iter().flat_map(|entry| &entry.buttons).any(|button| button.press == Press::AnswerKeep);
    let answer = (!has_it).then(|| view.pending.button(words::BUTTON_ANSWER, Press::AnswerKeep, true));
    Some(entry("keep news".into(), words::KEEP_NEWS_TITLE, said.into(), answer.into_iter().collect()))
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

/// `text` with a large first letter. The engine writes a reason as the end of a longer sentence. Its own name and that
/// of a setting stay as they are. None for an empty one.
fn as_a_sentence(text: &str) -> Option<String> {
    let text = text.trim();
    let first = text.split_whitespace().next()?;
    let a_name = first == words::NAME || first.contains('_');
    Some(if a_name { text.into() } else { with_a_large_letter(text) })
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
