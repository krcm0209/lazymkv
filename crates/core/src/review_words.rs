//! The words of the app's review page (the review page's design, parts 6 to 8): what each question asks and why, what
//! each answer does, what became of a track, what is still missing and why an answer is not taken, in short sentences
//! for a person who owns discs and has never seen this program. `lazymkvctl review` has its own words
//! (`review_doc::render`). A video is what the sheet calls a title, since a title is a name to most people (RC-6), and
//! a show's sheet says "the show" where a movie's says "the movie".
//!
//! `reasons` has the words of the facts, and `says` is the one way to those of a question. `choices` has the words of
//! the answers, `tracks` those of the tracks and `problems` what is missing or refused. `filed` says what a video gets
//! with the answers so far, and `samples` has the documents that the app is tested with. The page that shows the words
//! to the owner, `docs/phase5/review-words.md`, is made from this code (`page`, in the tests alone). Every name from
//! outside is cleaned here (`shown_text`). Pure.
//! Def: the review page's answers, task 9. Use: the desktop app.

mod choices;
mod filed;
#[cfg(test)]
mod page;
mod problems;
mod reasons;
#[cfg(test)]
mod samples;
#[cfg(test)]
mod tests;
mod tracks;

use crate::lookup::stale::civil_date;
use crate::review_cuts::hours_and_minutes;
use crate::review_doc::{shown_text, DocTitle, Item, ReviewDoc};
use crate::review_flow::{Flow, Question, QuestionId, WHOLE_ID};

pub use choices::{choice, file_name, found, ChoiceText};
pub use filed::{filed, Filed, FiledTrack};
pub use problems::{missing, not_changeable, refusal};
pub use reasons::{note_of_a_file, notes, says, Said};
pub use tracks::{track, TrackText};

/// What `question` asks, the large line of the sign. Two are no question but say what was found, and have no full stop.
pub fn asks(flow: &Flow, question: &Question) -> String {
    let doc = flow.doc();
    let whose = kind_word(doc);
    match &question.id {
        QuestionId::Identity => "Which movie or show is this?".to_string(),
        QuestionId::Folder => "Which folder should it go in?".to_string(),
        QuestionId::Episodes if question.titles.len() == 1 => "Which episode is this?".to_string(),
        QuestionId::Episodes => "Which episodes are these?".to_string(),
        QuestionId::Titles if question.fields.iter().any(|field| field.id == WHOLE_ID) => {
            "Is this the whole movie?".to_string()
        }
        QuestionId::Titles => "Which version do you want?".to_string(),
        QuestionId::Sound(_) => format!("Which sound track is the {whose}'s?"),
        QuestionId::Subtitles(_) => format!("Which subtitles are the {whose}'s?"),
        QuestionId::Collision(_) => "There is already a file with this name".to_string(),
        QuestionId::Damage => "The copy may be damaged".to_string(),
    }
}

/// The name of the title `title` of the sheet: "Video 2". They are numbered from 1 in the document's order. One that
/// is not on the sheet has no number.
pub fn video(doc: &ReviewDoc, title: &str) -> String {
    number(doc, title).map_or_else(|| "Another video".to_string(), |number| format!("Video {number}"))
}

// ---- What the parts share ----

/// What the disc holds, as a sentence calls it.
fn kind_word(doc: &ReviewDoc) -> &'static str {
    if doc.tv {
        "show"
    } else {
        "movie"
    }
}

/// The place of a title on the sheet, from 1.
fn number(doc: &ReviewDoc, title: &str) -> Option<usize> {
    doc.titles.iter().position(|each| each.key == title).map(|at| at + 1)
}

/// These titles inside a sentence: "video 2", "videos 2 and 4". None when the sheet has none of them.
fn videos(doc: &ReviewDoc, titles: &[String]) -> Option<String> {
    let numbers: Vec<String> = titles.iter().filter_map(|title| Some(number(doc, title)?.to_string())).collect();
    match numbers.len() {
        0 => None,
        1 => Some(format!("video {}", listed(&numbers))),
        _ => Some(format!("videos {}", listed(&numbers))),
    }
}

/// Episode numbers inside a sentence: "episode 4", "episodes 1 and 2", "episodes 1 to 3 and 5". In order, each once;
/// three and more in a row are a run. The terminal's own words (`plan::season::episode_numbers_text`) make one of two.
fn episodes(numbers: &[u32]) -> String {
    let mut sorted = numbers.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut words: Vec<String> = Vec::new();
    for run in sorted.chunk_by(|one, next| one.checked_add(1) == Some(*next)) {
        match run {
            [first, _, .., last] => words.push(format!("{first} to {last}")),
            short => words.extend(short.iter().map(u32::to_string)),
        }
    }
    let kind = if sorted.len() == 1 { "episode" } else { "episodes" };
    format!("{kind} {}", listed(&words))
}

/// "2", "2 and 4", "2, 4 and 5".
fn listed(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A day inside a sentence: "5 January". The terminal has it short (`review_doc::day_month`). Def: the review page's
/// answers, task 9. Use: here, and the desktop app for the days it says itself.
pub fn day(unix_secs: u64) -> String {
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November",
        "December",
    ];
    let (_, month, day) = civil_date(unix_secs);
    format!("{day} {}", MONTHS[(month.clamp(1, 12) - 1) as usize])
}

/// A name from outside, cleaned and in quotation marks.
fn quoted(name: &str) -> String {
    format!("\"{}\"", shown_text(name))
}

/// A length in seconds, rounded to the minute: "1 h 46 min". Def: the review page's answers, task 9. Use: here, and the
/// desktop app for the videos it names itself.
pub fn length(seconds: u32) -> String {
    match seconds.saturating_add(30) / 60 {
        0 => "less than 1 min".to_string(),
        minutes => hours_and_minutes(minutes),
    }
}

fn title_of<'a>(doc: &'a ReviewDoc, key: &str) -> Option<&'a DocTitle> {
    doc.titles.iter().find(|title| title.key == key)
}

fn item_of<'a>(doc: &'a ReviewDoc, id: &str) -> Option<(&'a DocTitle, &'a Item)> {
    doc.titles.iter().find_map(|title| Some((title, title.items.iter().find(|item| item.id == id)?)))
}
