//! What a screen reader says by itself when one page takes the place of another (SP-R24, SP-E74). Whoever sees the page
//! sees a new entry or a check that ended beside the sign; whoever only hears it would learn of neither.

use std::mem;

use super::waiting::followed_by;
use super::{Body, Entry, Running, Status};
use crate::words::{self, filled};

/// The status page in a window, and what a screen reader is told by itself of it. The window draws when Windows lets
/// it, and the page can change several times until then. So what is said is made from the page as it was drawn last and
/// the one that is drawn now: whatever is new since then is said at once, and nothing takes the place of something that
/// nobody has heard.
#[derive(Clone, Debug)]
pub struct Shown {
    status: Status,
    /// The page as it was drawn last, once it has changed since then.
    replaced: Option<Status>,
    said: String,
}

impl Shown {
    /// The page that a window opens with. Nothing is said of it: whoever opens the window reads the page.
    pub fn new(status: Status) -> Shown {
        Shown { status, replaced: None, said: String::new() }
    }

    /// The page as it is now.
    pub fn status(&self) -> &Status {
        &self.status
    }

    /// `status` takes the place of the page. False when it is equal, and nothing has to be drawn.
    pub fn show(&mut self, status: Status) -> bool {
        if status == self.status {
            return false;
        }
        let before = mem::replace(&mut self.status, status);
        self.replaced.get_or_insert(before);
        true
    }

    /// The page is drawn as it is now, and [`Shown::said`] has the news since the last drawing. Gives the page of that
    /// drawing if it has changed since then.
    pub fn draw(&mut self) -> Option<Status> {
        let before = self.replaced.take()?;
        if let Some(news) = news(&before, &self.status, &self.said) {
            self.said = news;
        }
        Some(before)
    }

    /// What a screen reader is told by itself, which it says when it changes. It stays until there is something new,
    /// and is empty before that.
    pub fn said(&self) -> &str {
        &self.said
    }
}

/// What is said when `now` takes the place of `before`, None for nothing: what happened to the disc whose page was
/// open, the sign's new state, what has come to wait for the user, and how a check of the user's ended. Never the
/// percentage. In a window `before` is the page that was drawn last ([`Shown`]).
///
/// `last` is what was said last. A screen reader hears only of a text that changes, so the same news once more end in a
/// space, which nobody hears.
pub fn news(before: &Status, now: &Status, last: &str) -> Option<String> {
    let new_state = |title: &str, state: &str| filled(words::NEW_STATE, &[("title", title), ("state", state)]);
    let new_sign = now.said != before.said;
    let banner = |status: &Status| status.banner.as_ref().map(|banner| banner.text.clone());
    // First what the user did themselves.
    let mut news: Vec<String> = banner(now).filter(|_| banner(now) != banner(before)).into_iter().collect();
    if new_sign {
        news.push(now.said.clone());
    }
    // The first page of a connection shows what has waited all along.
    if before.running == Running::Yes && now.running == Running::Yes {
        let known = |entry: &Entry| waiting(before).any(|other| other.key == entry.key);
        let told = |entry: &Entry| new_sign && now.about.contains(&entry.key);
        for entry in waiting(now).filter(|entry| !known(entry) && !told(entry)) {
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

/// The entries of "Waiting for you" that the user is told of. One that calls for nobody is not among them. It is news
/// again when it does: when an answer could not be saved (SP-E85), or the younger copy of a disc is deleted (SP-E103).
fn waiting(status: &Status) -> impl Iterator<Item = &Entry> {
    let entries = status.cards.iter().find_map(|card| match &card.body {
        Body::Entries { entries, .. } => Some(entries.as_slice()),
        _ => None,
    });
    entries.unwrap_or_default().iter().filter(|entry| entry.calls)
}
