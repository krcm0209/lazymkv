//! What a screen reader says by itself when one page takes the place of another (SP-R24, SP-E74). Whoever sees the page
//! sees a new entry or a check that ended beside the sign; whoever only hears it would learn of neither.

use super::waiting::followed_by;
use super::{Body, Entry, Running, Status};
use crate::words::{self, filled};

/// What is said when `now` takes the place of `before`, None for nothing: the sign's new state, what has come to wait
/// for the user, and how a check of the user's ended. Never the percentage.
///
/// `last` is what was said last. A screen reader hears only of a text that changes, so the same news once more end in a
/// space, which nobody hears.
pub fn news(before: &Status, now: &Status, last: &str) -> Option<String> {
    let new_state = |title: &str, state: &str| filled(words::NEW_STATE, &[("title", title), ("state", state)]);
    let new_sign = now.said != before.said;
    let mut news = Vec::new();
    if new_sign {
        news.push(now.said.clone());
    }
    // The first page of a connection shows what has waited all along.
    if before.running == Running::Yes && now.running == Running::Yes {
        let known = |entry: &Entry| waiting(before).iter().any(|other| other.key == entry.key);
        let told = |entry: &Entry| new_sign && now.about.contains(&entry.key);
        for entry in waiting(now).iter().filter(|entry| !known(entry) && !told(entry)) {
            let comes = new_state(&entry.title, words::CARD_WAITING);
            // A disc that failed and did not come out has two entries.
            if !news.contains(&comes) {
                news.push(comes);
            }
        }
        if now.checked.times != before.checked.times {
            news.push(new_state(words::CARD_NO_CHECK, now.checked.verdict.word()));
        }
    }
    let said = news.into_iter().reduce(|said, next| followed_by(&said, &next))?;
    Some(if said == last { said + " " } else { said })
}

/// The entries of "Waiting for you".
fn waiting(status: &Status) -> &[Entry] {
    let entries = status.cards.iter().find_map(|card| match &card.body {
        Body::Entries { entries, .. } => Some(entries.as_slice()),
        _ => None,
    });
    entries.unwrap_or_default()
}
