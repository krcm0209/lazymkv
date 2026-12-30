//! The words of the app's review page (the review page's design, parts 6 to 8): what each question asks and why, what
//! each answer does, what became of a track, what is still missing and why an answer is not taken, in short sentences
//! for a person who owns discs and has never seen this program. `lazymkvctl review` has its own words
//! (`review_doc::render`). A video is what the sheet calls a title, since a title is a name to most people (RC-6), and
//! a show's sheet says "the show" where a movie's says "the movie".
//!
//! `reasons` has the words of the facts, `choices` those of the answers, `tracks` those of the tracks and `problems`
//! what is missing or refused. The page that shows all of them to the owner, `docs/phase5/review-words.md`, is made
//! from this code (`page`, in the tests alone). Every name from outside is cleaned here (`shown_text`). Pure.
//! Def: the review page's answers, task 9. Use: the desktop app.

mod choices;
#[cfg(test)]
mod page;
mod problems;
mod reasons;
#[cfg(test)]
mod tests;
mod tracks;

use crate::review_cuts::hours_and_minutes;
use crate::review_doc::{extras_without_a_row, shown_text, DocTitle, Item, ReviewDoc};
use crate::review_facts::Fact;
use crate::review_flow::{Flow, Question, QuestionId, WHOLE_ID};

pub use choices::{choice, ChoiceText};
pub use problems::{missing, not_changeable, refusal};
pub use reasons::why;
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

/// What `question` says beside its facts (`why`), which have no value for it: that the disc is too short for the movie
/// that was picked, that some extras need no answer, and that several episodes are asked about as one.
pub fn also(flow: &Flow, question: &Question) -> Vec<String> {
    let doc = flow.doc();
    match &question.id {
        QuestionId::Identity => doc.identity.short.map(reasons::one_of_two_discs).into_iter().collect(),
        QuestionId::Episodes | QuestionId::Titles => extras(doc).into_iter().collect(),
        QuestionId::Sound(_) | QuestionId::Subtitles(_) if question.titles.len() > 1 => {
            let count = question.titles.len();
            vec![format!("These {count} episodes have the same tracks. Your answer goes for all of them.")]
        }
        _ => Vec::new(),
    }
}

/// The name of the title `title` of the sheet: "Video 2". They are numbered from 1 in the document's order. One that
/// is not on the sheet has no number.
pub fn video(doc: &ReviewDoc, title: &str) -> String {
    number(doc, title).map_or_else(|| "Another video".to_string(), |number| format!("Video {number}"))
}

/// The extras that stand in no row, since nothing is asked about them.
fn extras(doc: &ReviewDoc) -> Option<String> {
    let (count, beside_others) = extras_without_a_row(doc);
    let more = if beside_others { "more " } else { "" };
    let place = if doc.tv { "episodes" } else { "movie" };
    match count {
        0 => None,
        1 => Some(format!("1 {more}extra goes beside the {place}. It needs no answer.")),
        n => Some(format!("{n} {more}extras go beside the {place}. They need no answer.")),
    }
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
    match numbers.as_slice() {
        [] => None,
        [only] => Some(format!("video {only}")),
        [rest @ .., last] => Some(format!("videos {} and {last}", rest.join(", "))),
    }
}

/// A name from outside, cleaned and in quotation marks.
fn quoted(name: &str) -> String {
    format!("\"{}\"", shown_text(name))
}

/// A length in seconds, rounded to the minute: "1 h 46 min".
fn length(seconds: u32) -> String {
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

/// Every fact of the sheet.
fn facts(doc: &ReviewDoc) -> impl Iterator<Item = &Fact> {
    doc.points.iter().flat_map(|point| &point.facts)
}
