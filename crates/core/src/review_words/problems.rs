//! What is still missing, why an answer is not taken, and why a finished job can't be changed any more (the review
//! page's design, parts 6 to 8, and its table of codes).

use crate::refusal::RefusalCode;
use crate::remembered::TitleRole;
use crate::review_doc::{DocTitle, Item, ItemKind, ReviewDoc, FOLDER_ID, IDENTITY_ID};
use crate::review_facts::NotChangeable;
use crate::review_flow::{Flow, Missing, DAMAGE_ID, WHOLE_ID};

use super::reasons::no_library_folder;
use super::{day, item_of, kind_word, number, quoted, title_of, videos};

/// The sentences that a refusal and something missing share.
const PICK_A_FOLDER: &str = "Pick a folder from the list, or make a new one.";
const PICK_A_NAME: &str = "Pick a movie or show from the list, or search for it.";
const CHOOSE_THE_MOVIE: &str = "Choose the video that is the movie.";
const SAY_WHAT_EACH_IS: &str = "Say what each video is, or leave it out.";
const SAY_WHAT_IT_IS: &str = "Say what this video is.";
const SAY_WHETHER_TO_USE_IT: &str = "Say whether you want to use the copy.";
const SAY_WHETHER_IT_IS_WHOLE: &str = "Say whether this is the whole movie.";
const CHOOSE_AN_ANSWER: &str = "Choose one of the answers.";
const CHOOSE_A_FILE: &str = "Choose which one you want.";
const KEEP_AN_EPISODE: &str = "Keep at least one video as an episode.";
const TYPE_A_SEASON: &str = "Type the season first.";
const TYPE_A_NUMBER: &str = "Type an episode number, or leave this video out.";
const TYPE_IT_AGAIN: &str = "This video has a number of another season. Type its number again.";
const SAME_NAME: &str = "Two videos have the same name. Give each version its own.";
const ONE_MOVIE: &str = "Only one video can be the movie. Give each other version its own name.";
const SAME_EPISODE: &str = "Two videos have the same episode.";
const COPY_GONE: &str =
    "The copy of this disc is gone, so this can't be changed any more. Put the disc in to copy it again.";
const FOLDER_SILENT: &str = "The folder for unfinished copies does not answer.";

/// What has to be answered first. It can stand on the last page too, so a video is named where the sheet has several.
pub fn missing(flow: &Flow, missing: &Missing) -> String {
    let doc = flow.doc();
    match missing {
        Missing::Identity => PICK_A_NAME.to_string(),
        Missing::Folder => PICK_A_FOLDER.to_string(),
        Missing::NoLibraryFolder(kind) => no_library_folder(*kind),
        Missing::Season => TYPE_A_SEASON.to_string(),
        Missing::Episodes(titles) => numbers_missing(doc, titles),
        Missing::Video if doc.tv => KEEP_AN_EPISODE.to_string(),
        // The movie is chosen, and what another video is has not been said.
        Missing::Video if keeps_a_video(flow) => SAY_WHAT_EACH_IS.to_string(),
        Missing::Video => CHOOSE_THE_MOVIE.to_string(),
        Missing::SameName(_) if doc.tv => SAME_EPISODE.to_string(),
        Missing::SameName(titles) => same_name(flow, titles),
        Missing::FileInTheWay(title) => match which(doc, title) {
            Some(video) => format!("There is already a file with the name of {video}. Choose which one you want."),
            None => "There is already a file with this name. Choose which one you want.".to_string(),
        },
        Missing::OwnSound(title) => match which(doc, title) {
            Some(video) => {
                format!("For {video}, keep at least one sound track with the {}'s own sound.", kind_word(doc))
            }
            None => own_sound(doc),
        },
        Missing::Choice(field) if field == DAMAGE_ID => SAY_WHETHER_TO_USE_IT.to_string(),
        Missing::Choice(field) if field == WHOLE_ID => SAY_WHETHER_IT_IS_WHOLE.to_string(),
        Missing::Choice(field) => match item_of(doc, field).filter(|(_, item)| is_row(item)) {
            Some((title, _)) => match which(doc, &title.key) {
                Some(video) => format!("Say what {video} is."),
                None => SAY_WHAT_IT_IS.to_string(),
            },
            None => CHOOSE_AN_ANSWER.to_string(),
        },
    }
}

/// Whether `item` is what a video is: the movie, an episode, an extra or nothing.
fn is_row(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Title | ItemKind::Episode)
}

/// Whether some video of a movie's disc is kept, as it stands or by an answer.
fn keeps_a_video(flow: &Flow) -> bool {
    let is_kept = |role: &Option<TitleRole>| matches!(role, Some(TitleRole::Feature | TitleRole::Cut { .. }));
    flow.roles_so_far().iter().any(|(_, _, role)| is_kept(role))
}

/// Several of `titles` would get one file name. Nobody typed a name for the movie itself, and a version with a name of
/// the first release gets the movie's own.
fn same_name(flow: &Flow, titles: &[String]) -> String {
    let all = flow.roles_so_far().into_iter().filter(|(title, _, _)| titles.contains(&title.key));
    let roles: Vec<TitleRole> = all.filter_map(|(_, _, role)| role).collect();
    let movies = roles.iter().filter(|role| matches!(role, TitleRole::Feature)).count();
    let typed = roles.iter().find_map(|role| match role {
        TitleRole::Cut { edition } => Some(quoted(edition)),
        _ => None,
    });
    match (movies, typed) {
        (0, _) => SAME_NAME.to_string(),
        (1, Some(name)) => {
            format!("A version called {name} gets the same file name as the movie. Give it another name.")
        }
        _ => ONE_MOVIE.to_string(),
    }
}

/// `title` as "video 2", where the sheet has other videos.
fn which(doc: &ReviewDoc, title: &str) -> Option<String> {
    let number = number(doc, title).filter(|_| doc.titles.len() > 1)?;
    Some(format!("video {number}"))
}

/// The videos without a number, and those whose number is of another season than the one that was answered.
fn numbers_missing(doc: &ReviewDoc, titles: &[String]) -> String {
    let stands = |title: &&DocTitle| {
        title.episode.as_ref().is_some_and(|line| !line.suggested && !line.episodes.is_empty() && line.season.is_some())
    };
    let stands = |key: &&String| title_of(doc, key).filter(stands).is_some();
    let (moved, unnumbered): (Vec<&String>, Vec<&String>) = titles.iter().partition(stands);
    let named = |keys: Vec<&String>| {
        let keys: Vec<String> = keys.into_iter().cloned().collect();
        let which = videos(doc, &keys).filter(|_| doc.titles.len() > 1);
        (keys.len(), which)
    };
    let number = match named(unnumbered) {
        (0, _) => None,
        (1, Some(which)) => Some(format!("Type an episode number for {which}, or leave it out.")),
        (_, Some(which)) => Some(format!("Type an episode number for {which}, or leave them out.")),
        (_, None) => Some(TYPE_A_NUMBER.to_string()),
    };
    let again = match named(moved) {
        (0, _) => None,
        (1, Some(which)) => Some(format!("The number of {which} is of another season. Type it again.")),
        (_, Some(which)) => Some(format!("The numbers of {which} are of another season. Type them again.")),
        (_, None) => Some(TYPE_IT_AGAIN.to_string()),
    };
    number.into_iter().chain(again).collect::<Vec<String>>().join(" ")
}

fn own_sound(doc: &ReviewDoc) -> String {
    format!("Keep at least one sound track with the {}'s own sound.", kind_word(doc))
}

/// Why an answer or a request was refused; None for a code of a newer engine, where the engine's own text is shown.
/// `about` is the place the refusal names (`Refusal.about`). It can be one that the sheet does not show, so each
/// sentence stands without it.
pub fn refusal(doc: &ReviewDoc, code: RefusalCode, about: Option<&str>) -> Option<String> {
    let said = match code {
        RefusalCode::AnsweredAlready => "This disc was answered already.",
        RefusalCode::OutOfDate => "Something changed on this disc.",
        RefusalCode::Busy => "One moment",
        RefusalCode::NoJob => "lazymkv does not know this disc any more.",
        RefusalCode::NotWaiting => "There is nothing to answer for this disc now.",
        RefusalCode::StepRunning => "lazymkv is working on this disc. Wait until it is done, or stop it first.",
        RefusalCode::NotSaved => "lazymkv could not save that. Please try again.",
        RefusalCode::NothingChanged => "You have not changed anything.",
        RefusalCode::CopyGone => COPY_GONE,
        RefusalCode::FolderSilent => FOLDER_SILENT,
        RefusalCode::LibraryFolder => "The library folder can't be used. Please check it in the set-up.",
        RefusalCode::TmdbSilent => "TMDb did not answer. Please try again in a moment.",
        RefusalCode::TmdbUnknown => "TMDb has no movie or show with that address or number.",
        RefusalCode::NeedsAName => "Type a name to search for.",
        RefusalCode::NothingToRemember => "lazymkv can't remember this disc.",
        RefusalCode::NotAnIdentity => PICK_A_NAME,
        RefusalCode::NotOnSheet => "This question is gone.",
        RefusalCode::NotAChoice => "This can't be chosen here.",
        RefusalCode::Twice => "This was answered twice.",
        RefusalCode::FolderNotInList => PICK_A_FOLDER,
        RefusalCode::VersionNeedsName => "Give this version a name.",
        RefusalCode::SameName => SAME_NAME,
        RefusalCode::NothingKept if doc.tv => KEEP_AN_EPISODE,
        RefusalCode::NothingKept => CHOOSE_THE_MOVIE,
        RefusalCode::NeedsAnAnswer => needs_an_answer(doc, about),
        RefusalCode::NotCopied => "This video was not copied, so it can't be chosen.",
        RefusalCode::NoSound => return Some(own_sound(doc)),
        RefusalCode::TwoFirst => "Only one sound track can play first.",
        RefusalCode::NoMovieYet => "Choose the movie first.",
        RefusalCode::TracksLater => {
            "lazymkv asks about sound and subtitles after it took the videos from the copy."
        }
        RefusalCode::OtherKind if doc.tv => "These answers do not fit a show.",
        RefusalCode::OtherKind => "These answers do not fit a movie.",
        RefusalCode::NotAnEpisode => "Type a number, such as 3, 12-13 or s2e5.",
        RefusalCode::NotASeason => "Type a season number. 0 stands for the specials.",
        RefusalCode::NotAFirst => "Type the number of the first episode on this disc.",
        RefusalCode::NeedsAnEpisode => TYPE_A_NUMBER,
        RefusalCode::NeedsASeason => TYPE_A_SEASON,
        RefusalCode::SameEpisode => SAME_EPISODE,
        RefusalCode::OtherSeason => TYPE_IT_AGAIN,
        RefusalCode::Other => return None,
    };
    Some(said.to_string())
}

/// What lacks an answer has one code for every question, so the sentence goes by the place. The engine names a title by
/// its key where nothing says what it is.
fn needs_an_answer(doc: &ReviewDoc, about: Option<&str>) -> &'static str {
    match about {
        Some(IDENTITY_ID) => PICK_A_NAME,
        Some(FOLDER_ID) => PICK_A_FOLDER,
        Some(DAMAGE_ID) => SAY_WHETHER_TO_USE_IT,
        Some(WHOLE_ID) => SAY_WHETHER_IT_IS_WHOLE,
        Some(place) if title_of(doc, place).is_some() => SAY_WHAT_IT_IS,
        Some(place) => match item_of(doc, place).map(|(_, item)| item.kind) {
            Some(ItemKind::Title | ItemKind::Episode) => SAY_WHAT_IT_IS,
            Some(ItemKind::Collision) => CHOOSE_A_FILE,
            Some(ItemKind::Audio | ItemKind::Subtitle) | None => CHOOSE_AN_ANSWER,
        },
        None => CHOOSE_AN_ANSWER,
    }
}

/// Why nothing of a finished job can be changed any more.
pub fn not_changeable(why: &NotChangeable) -> String {
    let again = "so this can't be changed any more. Put the disc in to copy it again.";
    match why {
        NotChangeable::Kept { until_unix } => {
            format!("The copy of this disc was kept until {}, {again}", day(*until_unix))
        }
        NotChangeable::MadeRoom { on_unix } => {
            format!("The copy of this disc was deleted on {} to make room, {again}", day(*on_unix))
        }
        NotChangeable::Gone => COPY_GONE.to_string(),
        NotChangeable::NoAnswer => FOLDER_SILENT.to_string(),
        NotChangeable::Other => "This can't be changed any more.".to_string(),
    }
}
