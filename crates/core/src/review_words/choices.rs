//! What each answer does (the review page's design, parts 6.1 to 6.8).

use crate::lookup::tmdb::TmdbKind;
use crate::remembered::TitleRole;
use crate::review_doc::{
    capitalised, shown_text, DocShow, IdentityCandidate, Item, ItemKind, ReviewDoc, SEASON_ID,
};
use crate::review_facts::Became;
use crate::review_flow::{By, Choice, Does, Field, Flow};
use crate::review_tv;
use crate::tracks::SoundKind;

use super::reasons::FOLDER_LOOKED_FOR;
use super::{day, episodes, item_of, kind_word, quoted};

/// One answer in words. Def: the review page's answers, task 9. Use: the desktop app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceText {
    /// What happens, or the name that is picked.
    pub head: String,
    /// What it means or leads to, as a sentence. None where the head says it all.
    pub more: Option<String>,
}

/// What `choice` of `field` does. The version of a movie ends with the field that its name is typed in. An episode has
/// the number that the row has now, by an answer or as proposed, with TMDb's name for it.
pub fn choice(flow: &Flow, field: &Field, choice: &Choice) -> ChoiceText {
    let doc = flow.doc();
    let whose = kind_word(doc);
    let item = item_of(doc, &field.id).map(|(_, item)| item);
    let is_sound = item.is_some_and(|item| item.kind == ItemKind::Audio);
    let text = |head: &str| ChoiceText { head: head.to_string(), more: None };
    let with = |head: &str, more: &str| ChoiceText { head: head.to_string(), more: Some(more.to_string()) };
    match choice.does {
        Does::ThisOne => this_one(doc, &choice.word),
        Does::GoOn => with("Go on with what was copied.", "The other videos are left out."),
        Does::DeleteAndRemember => match flow.shown_identity().map(|identity| identity.kind) {
            Some(TmdbKind::Movie) => with(
                "Delete this copy and remember the movie.",
                "Put the disc in again, and lazymkv copies the movie.",
            ),
            Some(TmdbKind::Tv) | None => with(
                "Delete this copy and remember the show.",
                "Put the disc in again, and lazymkv copies the episodes.",
            ),
        },
        Does::UseFolder => use_folder(doc, &choice.word),
        Does::NewFolder => {
            let name = doc.folder.as_ref().map(|folder| quoted(&folder.new)).unwrap_or_default();
            text(&format!("Make a new folder, {name}."))
        }
        Does::LookAgain => with("Look again.", FOLDER_LOOKED_FOR),
        Does::TheMovie => text("This is the movie."),
        Does::Version => text("This is another version of it, called"),
        Does::Extra if doc.tv => {
            with("An extra", "Such as a deleted scene or an interview. It goes beside the episodes.")
        }
        Does::Extra => {
            with("This is an extra.", "Such as a deleted scene or an interview. It goes beside the movie.")
        }
        Does::LeaveOut if item.is_some_and(|item| item.kind == ItemKind::Episode) => text("Leave it out"),
        // Beside "Leave it out. It is a commentary." it says when it is meant.
        Does::LeaveOut if field.choices.iter().any(|each| each.does == Does::LeaveOutAsCommentary) => {
            with("Leave it out.", "For any other reason.")
        }
        Does::LeaveOut => text("Leave it out."),
        Does::Episode => episode(flow, field),
        Does::Keep => with("Keep it.", &format!("It is the {whose}'s sound.")),
        Does::KeepAsItIs => with("Keep it as it is.", &stays(doc, item, whose)),
        Does::PlayFirst => text("Keep it and play it first."),
        Does::KeepAsCommentary if is_sound => {
            with("Keep it as a commentary.", &format!("People talk about the {whose}."))
        }
        Does::KeepAsCommentary => text("Keep it as a commentary."),
        Does::LeaveOutAsCommentary if is_sound => {
            with("Leave it out.", &format!("It is a commentary: people talk about the {whose}."))
        }
        Does::LeaveOutAsCommentary => with("Leave it out.", "It is a commentary."),
        Does::KeepUsual => text("Keep it as the usual subtitles."),
        Does::KeepForDeaf => text("Keep it as subtitles for the deaf and hard of hearing."),
        Does::KeepParts => text("Keep it only for the parts where people speak another language."),
        Does::KeepFurther => text("Keep it as further subtitles."),
        Does::Both => with("Both.", &both(item)),
        Does::TheNewOne => with("The new one.", &replaced(doc)),
        Does::TheOldOne if deletes(flow, field, choice) => {
            with("The old one.", "It stays, and the copy of this disc is deleted.")
        }
        Does::TheOldOne => {
            let others = "It stays, and only this video is left out. The other videos you keep go to your library.";
            with("The old one.", others)
        }
        Does::UseAsItIs => text("Yes, use it as it is."),
        Does::AnotherMovie => with("It is another movie.", "lazymkv asks which one."),
        Does::UseAnyway => with("Use it anyway.", "It may skip or stop in places."),
        Does::DeleteCopy => {
            with("Delete this copy.", "Clean the disc and put it in again, and lazymkv copies it once more.")
        }
    }
}

/// A movie or show in words: its name, then its year and which of the two it is. It is one of the document's list, or
/// one that a search found. Def: the plan for the review page of a movie, task 2. Use: `choice`, the desktop app.
pub fn found(movie: &IdentityCandidate) -> ChoiceText {
    let kind = match movie.kind {
        TmdbKind::Movie => "movie",
        TmdbKind::Tv => "TV show",
    };
    let mut more = match movie.year {
        Some(year) => format!("{year}, {kind}."),
        None => format!("{}.", capitalised(kind)),
    };
    if movie.last_filed {
        more.push_str(" You added a disc of this show last.");
    }
    if movie.by_label {
        more.push_str(" Found by the disc's label.");
    }
    ChoiceText { head: shown_text(&movie.title), more: Some(more) }
}

/// The movie or show of the list that `word` picks.
fn this_one(doc: &ReviewDoc, word: &str) -> ChoiceText {
    let is_it = |kind: TmdbKind, id: i64| format!("{} {id}", kind.as_str()) == word;
    let listed = doc.identity.candidates.iter().find(|each| is_it(each.kind, each.id));
    listed.map_or_else(|| ChoiceText { head: "This one.".to_string(), more: None }, found)
}

/// A folder of the list, by its place there.
fn use_folder(doc: &ReviewDoc, word: &str) -> ChoiceText {
    let place = word.parse::<usize>().ok().and_then(|place| place.checked_sub(1));
    let found = doc.folder.as_ref().zip(place).and_then(|(folder, at)| folder.found.get(at));
    let used_for = found.and_then(|found| found.used_for.as_ref());
    ChoiceText {
        head: found.map_or_else(|| "Use this folder.".to_string(), |found| format!("Use {}.", quoted(&found.name))),
        more: used_for.map(|other| format!("lazymkv already uses this folder for {}.", quoted(other))),
    }
}

/// The number of a show's row, and TMDb's name for it.
fn episode(flow: &Flow, field: &Field) -> ChoiceText {
    let doc = flow.doc();
    let own = doc.show.as_ref().and_then(|show| show.season);
    let season = flow.given(SEASON_ID).and_then(|given| given.word.parse().ok()).or(own);
    let word = field.given.as_ref().map(|given| &given.word).or(field.proposed.as_ref());
    let role = word.and_then(|word| review_tv::episode_answer(&field.id, word, season.or(Some(0)), false).ok());
    let Some(TitleRole::Episodes { season: of, episodes: numbers }) = role else {
        return ChoiceText { head: "An episode".to_string(), more: Some("Type its number.".to_string()) };
    };
    let words = episodes(&numbers);
    if Some(of) != season.or(Some(0)) {
        let place = if of == 0 { "Specials".to_string() } else { format!("Season {of}") };
        return ChoiceText { head: format!("{place}, {words}"), more: None };
    }
    // The names on the sheet are those of its own season.
    let show = doc.show.as_ref().filter(|show| show.season == Some(of) && !show.listed.is_empty());
    let more = match (show, numbers.as_slice()) {
        (Some(show), [only]) => name_of(show, *only, is_typed(field)),
        _ => None,
    };
    ChoiceText { head: capitalised(&words), more }
}

/// Whether the user gave the row another number than it had. A number that stands can have a name of the disc list,
/// which the file keeps where TMDb has none.
fn is_typed(field: &Field) -> bool {
    field.given.as_ref().is_some_and(|given| given.by == By::User && Some(&given.word) != field.proposed.as_ref())
}

/// What TMDb calls the episode `number`. That it has no such one is said only of a number that the user typed: of any
/// other the sheet has a fact.
fn name_of(show: &DocShow, number: u32, is_typed: bool) -> Option<String> {
    match show.listed.iter().find(|each| each.number == number) {
        Some(found) => found.name.as_ref().map(|name| format!("TMDb calls it {}.", quoted(name))),
        None => is_typed.then(|| {
            format!("TMDb has no episode {number} in this season, so the file gets no episode name.")
        }),
    }
}

/// What a track is that is kept, and is not the movie's own sound.
fn stays(doc: &ReviewDoc, item: Option<&Item>, whose: &str) -> String {
    let title = item.and_then(|item| item_of(doc, &item.id)).map(|(title, _)| title);
    let mut tracks = title.into_iter().flat_map(|title| &title.tracks);
    let track = tracks.find(|track| item.is_some_and(|item| item.stream == Some(track.stream)));
    let kind = track.and_then(|track| match &track.became {
        Became::KeptSound { kind } => *kind,
        _ => None,
    });
    match kind {
        Some(SoundKind::Commentary) => format!("It is a commentary, not the {whose}'s own sound."),
        Some(SoundKind::AudioDescription) => {
            format!("It is a track for blind viewers, not the {whose}'s own sound.")
        }
        Some(SoundKind::MusicOnly) => format!("It has only the music, not the {whose}'s own sound."),
        Some(SoundKind::MusicAndEffects) => {
            format!("It has the music and the effects without the voices, not the {whose}'s own sound.")
        }
        Some(SoundKind::PictureInPicture) => {
            format!("It belongs to a small second picture that can be shown inside the {whose}.")
        }
        Some(SoundKind::SimplerCopy) => "It is a simpler copy of another sound track.".to_string(),
        None => format!("It is not the {whose}'s own sound."),
    }
}

/// What the second file is called, once lazymkv knows it.
fn both(item: Option<&Item>) -> String {
    let named = item.and_then(|item| {
        let second = file_name(item.second_path.as_ref()?);
        Some((number_in(file_name(item.path.as_ref()?), second)?, shown_text(second)))
    });
    match named {
        Some((number, second)) => {
            // "an 8", "an 11", "an 18", "an 80".
            let article = if number.starts_with('8') || ["11", "18"].contains(&number) { "an" } else { "a" };
            format!("The new one gets {article} {number} in its name: {second}.")
        }
        None => "The new one gets a number in its name.".to_string(),
    }
}

/// The name of the file at `path`, without its ending. Def: the review page's answers, task 9. Use: `choice`, and the
/// desktop app for the file that is in the way.
pub fn file_name(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.strip_suffix(".mkv").unwrap_or(name)
}

/// The number that `second` has and `first` lacks, where the two are alike but for that word. It can stand before the
/// name of a version or an episode.
fn number_in<'a>(first: &str, second: &'a str) -> Option<&'a str> {
    let mut words = first.split(' ');
    let added = second.split(' ').find(|word| words.next() != Some(*word))?;
    added.chars().all(|digit| digit.is_ascii_digit()).then_some(added)
}

/// What becomes of the file that is there. Without a day it is not kept for one: the job keeps what it replaces for 0
/// days.
fn replaced(doc: &ReviewDoc) -> String {
    match doc.aside_until_unix {
        Some(until) => format!("The old file is moved aside and kept until {}, then deleted.", day(until)),
        None => "The old file is moved aside and deleted soon after.".to_string(),
    }
}

/// Whether the copy is deleted once `choice` is the answer, since nothing else of the disc is kept.
fn deletes(flow: &Flow, field: &Field, choice: &Choice) -> bool {
    let mut after = flow.clone();
    after.answer(&field.id, &choice.word, By::User).is_ok() && after.deletes()
}
