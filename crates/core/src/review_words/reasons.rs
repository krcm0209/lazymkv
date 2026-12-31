//! Why a question is asked: the words of the facts of a sheet (the review page's design, parts 6.1 to 6.9).

use crate::decision::{MisnumberedEpisode, UnlistedEpisode};
use crate::disc::StreamKind;
use crate::keep::{MissingPass, Pass};
use crate::lookup::Kind;
use crate::menu::AudioRole;
use crate::plan::guards::{OffLength, ShortFilm};
use crate::review::ReviewReason;
use crate::review_cuts::hours_and_minutes;
use crate::review_doc::{
    capitalised, extras_without_a_row, is_open, DocTitle, HeldAs, PointKind, ReviewDoc, FOLDER_ID, IDENTITY_ID,
    SEASON_ID,
};
use crate::review_facts::{Became, Fact, NoOwnSound};
use crate::review_flow::{By, Flow, Question, QuestionId, COPIED_ID, WHOLE_ID};
use crate::review_tv::{EXTRA, FIRST_ID, NOT_WANTED};
use crate::tracks::SubtitleRole;

use super::{episodes, item_of, kind_word, length, number, quoted, title_of, track, video, videos};

/// A sentence, and the key of the one video that it has to stand at, since it does not name that video itself. None for
/// what can be read without a video beside it. At a question a sentence with a key stands at that video's row, and
/// under the sign where the question has no such row, like those without a key. The last page has no rows: there it
/// stands in the block of that video, or after the video's name (`video`). Def: the review page's answers, task 9.
/// Use: the desktop app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    pub title: Option<String>,
}

/// What `question` says beside its sign, each sentence once: why it is asked, what else is to know about it, and what
/// the disc list is where that is named first. What an open question before it has said, which videos were not copied
/// and how short the movie is, is not said again: a person reads them one after the other, and need not read one that
/// is not open. Where none is open, as for a finished job, all of them are alike and each counts as read. A sentence
/// about one of several videos has that one's key, and so does each that says "this video". Empty for a file in the
/// way, whose sign says it all. Def: the review page's answers, task 9. Use: the desktop app.
pub fn says(flow: &Flow, question: &Question) -> Vec<Said> {
    let doc = flow.doc();
    let questions = flow.questions();
    let none_is_open = !questions.iter().any(|each| each.open);
    let earlier = questions.into_iter().take_while(|each| each.id != question.id);
    let before: Vec<Question> = earlier.filter(|each| each.open || none_is_open).collect();
    let mut said = own(flow, &before, question);
    let names_the_list = |before: &[Question], question: &Question| {
        let names = |text: &str| text.contains("disc list");
        own(flow, before, question).iter().any(|said| names(&said.text))
            || of_its_tracks(doc, question).iter().any(|became| names(became))
    };
    let is_explained = before.iter().enumerate().any(|(at, earlier)| names_the_list(&before[..at], earlier));
    if !is_explained && names_the_list(&before, question) {
        said.push(under_the_sign(DISC_LIST.to_string()));
    }
    said
}

/// What the last page says that no question has said: the facts of what takes no answer now, as that the file in the
/// way is gone, and the general sentence where nothing at all is asked (design, part 6). Two videos can have the same
/// sentence here, which only its key tells apart (`Said`). Def: the review page's answers, task 9. Use: the desktop
/// app.
pub fn notes(flow: &Flow) -> Vec<Said> {
    let doc = flow.doc();
    let questions = flow.questions();
    let titles: Vec<String> = doc.titles.iter().map(|title| title.key.clone()).collect();
    let mut said = Vec::new();
    // A copy that may be damaged is a question, though its point takes no answer.
    for point in doc.points.iter().filter(|point| !point.answerable && point.kind != PointKind::Rip) {
        let is_new = |fact: &&Fact| !questions.iter().any(|question| question.facts.contains(fact));
        let in_doubt = point.items.iter().filter_map(|id| Some(item_of(doc, id)?.1.in_doubt)).collect();
        let place = Place { titles: &titles, facts: &point.facts, in_doubt, is_group: false };
        said.extend(point.facts.iter().filter(is_new).filter_map(|fact| place.says(flow, fact)));
    }
    let is_asked = questions.iter().any(|question| question.open);
    if said.is_empty() && !is_asked && doc.held != HeldAs::Filed {
        said.push(under_the_sign(NOT_SURE_ENOUGH.to_string()));
    }
    once(said)
}

/// What `notes` says of the file that was in the way of the video `title`, for whoever shows it beside that video's
/// file. None where no such file is gone. Def: the desktop app's review page, task 7. Use: the desktop app.
pub fn note_of_a_file(flow: &Flow, title: &str) -> Option<String> {
    let mut facts = flow.doc().points.iter().filter(|point| !point.answerable).flat_map(|point| &point.facts);
    let is_gone = facts.any(|fact| matches!(fact, Fact::NothingThere { title: of } if of == title));
    is_gone.then(|| nothing_there(flow, title))
}

/// Where facts stand together: at a question, or at a point that takes no answer.
struct Place<'a> {
    titles: &'a [String],
    facts: &'a [Fact],
    /// For each video or track that is shown, whether a reason is about it.
    in_doubt: Vec<bool>,
    /// Whether several episodes with the same tracks are asked about as one.
    is_group: bool,
}

impl<'a> Place<'a> {
    fn of(question: &'a Question) -> Place<'a> {
        let is_about_tracks = matches!(question.id, QuestionId::Sound(_) | QuestionId::Subtitles(_));
        let is_group = is_about_tracks && question.titles.len() > 1;
        let in_doubt = question.fields.iter().map(|field| field.in_doubt).collect();
        Place { titles: &question.titles, facts: &question.facts, in_doubt, is_group }
    }

    /// The sentence of `fact`, at its video.
    fn says(&self, flow: &Flow, fact: &Fact) -> Option<Said> {
        Some(self.at_its_video(sentence(flow, self, fact)?, fact.title()))
    }

    /// `text` at the video that it is about: `title`, or else the only one. What is said of one episode of a group is
    /// true of all of them, and the errors of a copy of the whole disc are of no single video.
    fn at_its_video(&self, text: String, title: Option<&str>) -> Said {
        let is_of_all = self.is_group || text == COPY_NOT_RIGHT;
        let is_of_one = self.titles.len() > 1 || text.to_lowercase().contains("this video");
        let only = || self.titles.first().filter(|_| self.titles.len() == 1).cloned();
        let title = title.map(str::to_string).or_else(only).filter(|_| is_of_one && !is_of_all);
        Said { text, title }
    }
}

fn under_the_sign(text: String) -> Said {
    Said { text, title: None }
}

/// The sentences of `question` itself. `before`: the open questions that are read before it.
fn own(flow: &Flow, before: &[Question], question: &Question) -> Vec<Said> {
    let is_said = |fact: &Fact| match fact {
        Fact::NotCopied { .. } | Fact::ShortMovie { .. } => before.iter().any(|each| each.facts.contains(fact)),
        // The sign of the question about a file.
        Fact::Reason { reason: ReviewReason::PathCollision, .. } => matches!(question.id, QuestionId::Collision(_)),
        _ => false,
    };
    let place = Place::of(question);
    let new = question.facts.iter().filter(|fact| !is_said(fact));
    let mut said: Vec<Said> = new.filter_map(|fact| place.says(flow, fact)).collect();
    if said.is_empty() {
        said = left_to_say(flow.doc(), question);
    }
    said.extend(beside(flow.doc(), question).map(under_the_sign));
    once(said)
}

/// What a question about the videos says when its facts say nothing new: the reasons in their own words, else what
/// lazymkv does not know of the videos, so that an open one is never silent.
fn left_to_say(doc: &ReviewDoc, question: &Question) -> Vec<Said> {
    if !matches!(question.id, QuestionId::Episodes | QuestionId::Titles) {
        return Vec::new();
    }
    let place = Place::of(question);
    let of_a_reason = |fact: &Fact| {
        let (reason, title) = match fact {
            Fact::Reason { reason, title } => (*reason, title.as_deref()),
            Fact::ShortMovie { .. } => (ReviewReason::FilmTooShort, None),
            _ => return None,
        };
        Some(place.at_its_video(reason_words(doc, &place, reason, title), title))
    };
    let mut said: Vec<Said> = question.facts.iter().filter_map(of_a_reason).collect();
    if said.is_empty() && question.open {
        said.push(place.at_its_video(not_mapped(doc, place.titles), None));
    }
    said
}

/// What `question` says beside its facts: that some extras need no answer, and that several episodes are asked about
/// as one.
fn beside(doc: &ReviewDoc, question: &Question) -> Option<String> {
    let count = question.titles.len();
    match question.id {
        QuestionId::Episodes | QuestionId::Titles => extras(doc),
        QuestionId::Sound(_) | QuestionId::Subtitles(_) if count > 1 => {
            Some(format!("These {count} episodes have the same tracks. Your answer goes for all of them."))
        }
        _ => None,
    }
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

/// What becomes of the tracks that stand at `question`: all of its videos' own of the kind that it is about.
fn of_its_tracks(doc: &ReviewDoc, question: &Question) -> Vec<String> {
    let kind = match question.id {
        QuestionId::Sound(_) => StreamKind::Audio,
        QuestionId::Subtitles(_) => StreamKind::Subtitles,
        _ => return Vec::new(),
    };
    let titles = question.titles.iter().filter_map(|title| title_of(doc, title));
    titles.flat_map(|title| &title.tracks).filter(|each| each.kind == kind).map(|each| track(each).became).collect()
}

/// Each sentence once at its place, where it is said first. The same words can stand at two videos.
fn once(said: Vec<Said>) -> Vec<Said> {
    let mut all: Vec<Said> = Vec::new();
    for each in said {
        if !all.contains(&each) {
            all.push(each);
        }
    }
    all
}

/// What `fact` says, which stands at `place`. None where another sentence says it: a reason beside its exact fact, and
/// that the movie is filed as it stands, which an answer says. A fact that nobody knows here has the general sentence.
fn sentence(flow: &Flow, place: &Place, fact: &Fact) -> Option<String> {
    let (doc, facts) = (flow.doc(), place.facts);
    let said = match fact {
        Fact::Reason { reason, title } => {
            let title = title.as_deref();
            return (!is_said_already(doc, facts, *reason, title)).then(|| reason_words(doc, place, *reason, title));
        }
        Fact::ShortMovie { held, long_enough } if long_enough.is_empty() => one_of_two_discs(*held),
        Fact::ShortMovie { held, long_enough } => too_short(doc, *held, long_enough),
        Fact::Unlisted { held, .. } => unlisted(doc, held),
        Fact::Misnumbered { held, taken, .. } => misnumbered(held, taken),
        Fact::LengthOff { held, .. } => off_length(held),
        Fact::OneName { titles } => {
            let are_shown = titles.iter().filter(|title| number(doc, title).is_some()).count() > 1;
            let which = videos(doc, titles).filter(|_| are_shown).unwrap_or_else(|| "two videos".to_string());
            format!("{} would have the same file name.", capitalised(&which))
        }
        Fact::FolderGone { name } => {
            format!("The folder {} is not in your library any more. Does it have its old name back?", quoted(name))
        }
        Fact::FoldersFound { count: 0 } | Fact::FilesAsItStands => return None,
        Fact::FoldersFound { count: 1 } => FOLDER_FOUND.to_string(),
        Fact::FoldersFound { count } => format!("Your library already has {count} folders that look like this one."),
        Fact::FoldersNotListed => FOLDER_LOOKED_FOR.to_string(),
        Fact::NoLibraryFolder { kind } => no_library_folder(*kind),
        Fact::NotCopied { count, kind } => return not_copied(doc, facts, *count, *kind),
        Fact::NothingThere { title } => nothing_there(flow, title),
        Fact::NotMeasured { title, pass } => not_measured(doc, title, pass).to_string(),
        Fact::MenuOnMain { role, .. } => menu_on_main(doc, *role),
        Fact::NoOwnSound { why, .. } => no_own_sound(doc, *why),
        Fact::CopiedWhole => "lazymkv copied the whole disc. Now it has to know which videos you want.".to_string(),
        // One that only repeats another video is not kept, so somebody who wants it has to say so.
        Fact::LeftOpenIsExtra => {
            "A video without an answer is kept as an extra, unless it only repeats another video.".to_string()
        }
        Fact::LeftOut { titles, plays_all } => return left_out(titles.len(), plays_all.len()),
        Fact::Other => NOT_SURE_ENOUGH.to_string(),
    };
    Some(said)
}

const NOT_SURE_ENOUGH: &str = "lazymkv was not sure enough to do this by itself. Please look it over.";
pub(super) const DISC_LIST: &str = "The disc list is thediscdb.com, a public list of what is on each disc.";
const FOLDER_FOUND: &str = "Your library already has a folder that looks like this one.";
/// What "Look again" does, and what an approval does where the folders cannot be shown (design part 6.3).
pub(super) const FOLDER_LOOKED_FOR: &str = "lazymkv looks for the folder in your library again.";
/// The copy of the whole disc has errors, and which video has them is not known.
const COPY_NOT_RIGHT: &str = "Parts of the copy are not right, so some picture or sound may be damaged.";
const NO_SOUND_YOU_WANT: &str = "The disc has no sound in a language you want.";

/// The disc holds far less than the movie, and nothing else on it is long enough (design parts 6.1 and 6.4).
fn one_of_two_discs(held: ShortFilm) -> String {
    let (here, whole) = (length(held.seconds), hours_and_minutes(held.runtime_min));
    format!("This disc holds {here} of a movie that runs {whole}. It may be one of two discs.")
}

pub(super) fn no_library_folder(kind: Kind) -> String {
    match kind {
        Kind::Movie => "There is no folder for movies yet.".to_string(),
        Kind::Tv => "There is no folder for shows yet.".to_string(),
    }
}

/// Nothing is at the place of the video `title` any more. What is tried again is to put the video there, so that is
/// promised only while it still goes there.
fn nothing_there(flow: &Flow, title: &str) -> String {
    let gone = "The file that was in the way is gone.";
    if !is_put_there(flow, title) {
        return gone.to_string();
    }
    let what = if flow.doc().tv { "video" } else { "movie" };
    format!("{gone} lazymkv tries again to put the {what} there.")
}

/// Whether the video `title` still goes to the place that its file had. It does not while the folder is asked for, nor
/// once an answer of the user is about this video, the season, the movie or show, or the folder: the engine makes a new
/// name from those. What Next takes over changes nothing.
fn is_put_there(flow: &Flow, title: &str) -> bool {
    let doc = flow.doc();
    let of_the_job = [IDENTITY_ID, COPIED_ID, WHOLE_ID, FOLDER_ID, SEASON_ID, FIRST_ID];
    let of_the_video = title_of(doc, title).into_iter().flat_map(|title| &title.items).map(|item| item.id.as_str());
    let is_the_users = |field: &str| flow.given(field).is_some_and(|given| given.by == By::User);
    let asks_the_folder = doc.points.iter().any(|point| point.kind == PointKind::Folder && is_open(doc, point));
    let is_answered = of_the_job.into_iter().chain(of_the_video).any(is_the_users);
    !asks_the_folder && !is_answered && !flow.leaves_its_paths() && !flow.deletes()
}

/// Whether one of `facts` says `reason` in a better sentence: the exact fact for the same thing.
fn is_said_already(doc: &ReviewDoc, facts: &[Fact], reason: ReviewReason, title: Option<&str>) -> bool {
    let is_about = |other: &String| title.is_none_or(|title| title == other);
    let exact = |fact: &Fact| match (reason, fact) {
        (ReviewReason::FilmTooShort, Fact::ShortMovie { .. })
        | (ReviewReason::EpisodeUnlisted, Fact::Unlisted { .. })
        | (ReviewReason::EpisodeMisnumbered, Fact::Misnumbered { .. })
        | (ReviewReason::EpisodeLengthOff, Fact::LengthOff { .. }) => true,
        // What was taken for a show and is a movie is not mapped, since its video was left behind.
        (ReviewReason::TvUnmapped, Fact::NotCopied { kind: Kind::Tv, .. }) => !doc.tv,
        (ReviewReason::FolderFound, Fact::FoldersFound { count }) => *count > 0,
        (ReviewReason::FolderFound, Fact::FolderGone { .. } | Fact::FoldersNotListed) => true,
        (ReviewReason::NoWantedAudio, Fact::NoOwnSound { title, .. })
        | (ReviewReason::AudioReferenceUnclear, Fact::MenuOnMain { title, .. })
        | (ReviewReason::PathCollision, Fact::NothingThere { title }) => is_about(title),
        // Not read, they can't be told apart. That two of them do not match was found all the same.
        (ReviewReason::SubtitleAmbiguous, Fact::NotMeasured { title: other, pass }) => {
            pass.pass == Pass::Subtitles && is_about(other) && !do_differ(doc, title)
        }
        (ReviewReason::PathCollision, Fact::OneName { titles }) => title.is_none() || titles.iter().any(is_about),
        _ => false,
    };
    facts.iter().any(exact)
}

/// The sentence of a reason alone.
fn reason_words(doc: &ReviewDoc, place: &Place, reason: ReviewReason, title: Option<&str>) -> String {
    let whose = kind_word(doc);
    // A title is named only where there are others.
    let which = title.filter(|_| doc.titles.len() > 1).and_then(|title| number(doc, title));
    // What the plan of a movie found says nothing true of a show's disc, but that its episodes are not mapped.
    let is_of_a_movie = matches!(
        reason,
        ReviewReason::TitleAmbiguous
            | ReviewReason::FilmTooShort
            | ReviewReason::MultipleFeatures
            | ReviewReason::UnnamedCut
    );
    match if doc.tv && is_of_a_movie { ReviewReason::TvUnmapped } else { reason } {
        ReviewReason::IdentityUnknown => "lazymkv could not find out which movie or show this is.",
        ReviewReason::IdentityAmbiguous => "lazymkv is not sure which movie or show this is.",
        ReviewReason::FolderFound => FOLDER_FOUND,
        ReviewReason::TvUnmapped => return not_mapped(doc, place.titles),
        ReviewReason::TitleAmbiguous => {
            "lazymkv can't tell which video is the movie. Several look alike, or the best match is much longer or \
             shorter than the movie."
        }
        ReviewReason::FilmTooShort => "The video that lazymkv chose is much shorter than the movie.",
        ReviewReason::MultipleFeatures => {
            "More than one video looks like the movie. They may be different versions."
        }
        ReviewReason::UnnamedCut => {
            "One video looks like another version of the movie, but the disc does not say which."
        }
        ReviewReason::EpisodeUnlisted => "TMDb does not have an episode with one of these numbers.",
        ReviewReason::EpisodeMisnumbered => {
            "The disc list gives an episode a number that does not fit its name."
        }
        ReviewReason::EpisodeLengthOff => "A video is much longer or shorter than its episode should be.",
        ReviewReason::OriginalLanguageMissing => {
            return format!("lazymkv found no sound in the {whose}'s original language that is the {whose}'s own.");
        }
        ReviewReason::NoWantedAudio => NO_SOUND_YOU_WANT,
        ReviewReason::AudioReferenceUnclear => {
            return format!("lazymkv is not sure which sound track is the {whose}'s own.");
        }
        ReviewReason::CommentaryDetected => {
            return format!("One sound track sounds like people talking about the {whose}.");
        }
        ReviewReason::SubtitleAmbiguous if do_differ(doc, title) => {
            return format!(
                "Two subtitle tracks do not say the same. lazymkv can't tell which one goes with the {whose}."
            );
        }
        ReviewReason::SubtitleAmbiguous => unclear_subtitles(&place.in_doubt),
        ReviewReason::RememberedStreamsDiffer => {
            "You answered this disc before, but its tracks are different now. So lazymkv asks again."
        }
        ReviewReason::PathCollision => "There is already a file with this name.",
        ReviewReason::CopyHashErrors => COPY_NOT_RIGHT,
        ReviewReason::VerifyFailed => {
            let video = which.map_or_else(|| "this video".to_string(), |number| format!("video {number}"));
            return format!("The copy of {video} failed its check twice, so it may not be complete.");
        }
        ReviewReason::ReadErrors => match which {
            Some(number) => return format!("The drive could not read parts of video {number}."),
            None => "The drive could not read parts of the disc.",
        },
    }
    .to_string()
}

/// What lazymkv does not know of `titles`. A movie that was picked for a disc of a show has no episodes, and a number
/// that is proposed is not unknown.
fn not_mapped(doc: &ReviewDoc, titles: &[String]) -> String {
    if !doc.tv {
        return "lazymkv took this disc for a show, so it does not know which video is the movie.".to_string();
    }
    let is_numbered = |title: &DocTitle| title.episode.as_ref().is_some_and(|line| !line.episodes.is_empty());
    let which = if titles.len() == 1 { "which episode this video is" } else { "which episodes these videos are" };
    match titles.iter().filter_map(|title| title_of(doc, title)).any(is_numbered) {
        true => format!("lazymkv is not sure {which}."),
        false => format!("lazymkv does not know {which}."),
    }
}

/// Of how many subtitle tracks lazymkv can't tell what they are for; `in_doubt`: for each track that is shown, whether
/// it is one of them. Where none is marked, as on the sheet of an older job, that is all of them.
fn unclear_subtitles(in_doubt: &[bool]) -> &'static str {
    let marked = in_doubt.iter().filter(|is_one| **is_one).count();
    match (marked, in_doubt.len()) {
        (_, 1) => "lazymkv can't tell what this subtitle track is for.",
        (1, _) => "lazymkv can't tell what one of these subtitle tracks is for.",
        (some, all) if (1..all).contains(&some) => "lazymkv can't tell what some of these subtitle tracks are for.",
        _ => "lazymkv can't tell what each of these subtitle tracks is for.",
    }
}

/// Whether two subtitle tracks of `title` were compared and do not match, which only their timing shows ("alignment"):
/// lazymkv then keeps both as the usual ones. Every other doubt is about what a track is for.
fn do_differ(doc: &ReviewDoc, title: Option<&str>) -> bool {
    let tracks = title.and_then(|title| title_of(doc, title)).map(|title| title.tracks.as_slice()).unwrap_or_default();
    let is_usual_by_timing = |became: &Became| {
        matches!(became, Became::KeptSubtitles { role: SubtitleRole::Regular, how, .. } if how == "alignment")
    };
    tracks.iter().filter(|track| is_usual_by_timing(&track.became)).count() > 1
}

/// The movie's video is too short, and other videos are long enough.
fn too_short(doc: &ReviewDoc, held: ShortFilm, long_enough: &[String]) -> String {
    let is_kept = |title: &&DocTitle| ![NOT_WANTED, EXTRA].contains(&title.role.as_str());
    let of_that_length = |title: &&DocTitle| title.seconds == Some(held.seconds);
    let short = doc.titles.iter().filter(is_kept).find(of_that_length);
    let short = short.map_or_else(|| "The chosen video".to_string(), |title| video(doc, &title.key));
    let (runs, whole) = (length(held.seconds), hours_and_minutes(held.runtime_min));
    let mut said = format!("{short} runs {runs}, and the movie runs {whole}.");
    if let Some(which) = videos(doc, long_enough) {
        let verb = if long_enough.iter().filter(|key| number(doc, key).is_some()).count() == 1 { "is" } else { "are" };
        said = format!("{said} {} {verb} long enough.", capitalised(&which));
    }
    if left_on_the_disc(doc, long_enough) {
        said.push_str(" Another video on this disc is long enough to be the movie, but lazymkv did not copy it.");
    }
    said
}

/// Whether one of these titles was not copied: it is not on the sheet.
fn left_on_the_disc(doc: &ReviewDoc, titles: &[String]) -> bool {
    titles.iter().any(|key| number(doc, key).is_none())
}

/// The videos that were left on the disc, since it was copied as `kind`. How many videos the disc has is not on the
/// sheet, so only those are counted. A longer video that the fact of the short movie names is not said twice.
fn not_copied(doc: &ReviewDoc, facts: &[Fact], count: u32, kind: Kind) -> Option<String> {
    let (taken_for, could_be) = match (kind, count) {
        (Kind::Movie, 1) => ("a movie", "an episode"),
        (Kind::Movie, _) => ("a movie", "episodes"),
        (Kind::Tv, _) => ("a show", "the movie"),
    };
    let is_said = |fact: &Fact| match fact {
        Fact::ShortMovie { long_enough, .. } => left_on_the_disc(doc, long_enough),
        _ => false,
    };
    let which = match count {
        0 => return None,
        _ if facts.iter().any(is_said) => return Some(format!("lazymkv took this disc for {taken_for}.")),
        1 => "1 video".to_string(),
        n => format!("{n} videos"),
    };
    Some(format!("lazymkv took this disc for {taken_for} and did not copy {which} that could be {could_be}."))
}

/// The numbers of a video that TMDb does not have. The fact has all numbers of the video, so which of several is
/// missing is said only where the sheet has the season's list.
fn unlisted(doc: &ReviewDoc, held: &UnlistedEpisode) -> String {
    let show = doc.show.as_ref().filter(|show| show.season == Some(held.season));
    let place = match (show.is_some(), held.season) {
        (true, _) => "in this season".to_string(),
        (false, 0) => "among the specials".to_string(),
        (false, season) => format!("in season {season}"),
    };
    if held.listed.is_none() {
        return match held.season {
            0 => "TMDb has no specials of this show.".to_string(),
            season => format!("TMDb has no season {season} of this show."),
        };
    }
    let listed = show.map(|show| &show.listed).filter(|listed| !listed.is_empty());
    let lacks = |number: &&u32| listed.is_some_and(|listed| !listed.iter().any(|each| each.number == **number));
    let known: Vec<u32> = held.episodes.iter().filter(lacks).copied().collect();
    let missing = if known.is_empty() { &held.episodes } else { &known };
    let numbers = episodes(missing);
    match (missing.as_slice(), known.is_empty()) {
        ([_], _) | (_, false) => format!("TMDb has no {numbers} {place}."),
        ([one, other], _) => format!("TMDb lacks episode {one} or {other} {place}, or both."),
        _ => format!("TMDb does not have all of {numbers} {place}."),
    }
}

fn misnumbered(held: &MisnumberedEpisode, taken: &[u32]) -> String {
    let (given, fitting) = (episodes(&held.episodes), episodes(&held.fitting));
    let said = format!("The disc list calls this {given}, but its name, {}, belongs to {fitting}.", quoted(&held.name));
    match taken {
        [] => said,
        _ => format!("{said} You already have {}, from another disc of this season.", episodes(taken)),
    }
}

fn off_length(held: &OffLength) -> String {
    let numbers = capitalised(&episodes(&held.episodes));
    let (runs, listed) = (length(held.seconds), hours_and_minutes(held.listed_min));
    let together = if held.episodes.len() > 1 { " together" } else { "" };
    format!("This video runs {runs}. {numbers} should run {listed}{together}.")
}

fn not_measured(doc: &ReviewDoc, title: &str, missing: &MissingPass) -> &'static str {
    match missing.pass {
        Pass::Levels => "lazymkv did not measure these sound tracks, so one of them could be a commentary.",
        Pass::Checksums if missing.both_named => {
            "Two sound tracks seem to be the same, but the disc's menu gives each its own name. lazymkv did not \
             compare them, so it can't tell which name is right."
        }
        Pass::Checksums if missing.for_menu => {
            "Two sound tracks seem to be the same, but the disc's menu names only one of them. lazymkv did not \
             compare them, so the name could be meant for both."
        }
        Pass::Checksums => "lazymkv did not compare the sound tracks, so one of them could be there twice.",
        Pass::Subtitles => {
            let tracks = title_of(doc, title).map(|title| title.tracks.as_slice()).unwrap_or_default();
            let is_counted =
                |place: &u32| tracks.iter().any(|track| track.stream == *place && track.lines.is_some());
            match missing.streams.iter().all(is_counted) {
                true => "lazymkv did not read these subtitles, so it only knows how many lines they have.",
                false => "lazymkv did not read these subtitles, so it can't tell what they are for.",
            }
        }
        Pass::MenuMap => "lazymkv did not look at the disc's menu, so it does not know what the menu calls the tracks.",
    }
}

/// What the disc's menu says against the main sound track. It names no main track itself: where it calls other tracks
/// something else, another one would be the main track without those.
fn menu_on_main(doc: &ReviewDoc, role: Option<AudioRole>) -> String {
    match role {
        Some(AudioRole::Commentary) => "The disc's menu calls the main sound track a commentary.".to_string(),
        Some(AudioRole::AudioDescription) => {
            "The disc's menu calls the main sound track a track for blind viewers.".to_string()
        }
        Some(AudioRole::Programme) | None => format!(
            "The disc's menu calls some sound tracks a commentary or a track for blind viewers. So lazymkv is not sure \
             which one is the {}'s own.",
            kind_word(doc),
        ),
    }
}

fn no_own_sound(doc: &ReviewDoc, why: NoOwnSound) -> String {
    let whose = kind_word(doc);
    match why {
        NoOwnSound::NoneWanted => NO_SOUND_YOU_WANT,
        NoOwnSound::NoneKept => "No sound track in a language you want is kept.",
        NoOwnSound::OnlySpecial => {
            return format!(
                "The only sound in your languages is a commentary or something else that is not the {whose}'s own \
                 sound."
            );
        }
        NoOwnSound::MayBeCommentary => "The only sound in your languages may be a commentary.",
        NoOwnSound::OneWithoutLanguage => {
            "No sound track is marked with a language you want. One does not say its language. It is kept, since it \
             may be the right one."
        }
        NoOwnSound::SomeWithoutLanguage => {
            "No sound track is marked with a language you want. Some do not say their language. They are kept, since \
             one of them may be the right one."
        }
        NoOwnSound::MenuSaysCommentary => "The disc's menu calls the only sound in your languages a commentary.",
        NoOwnSound::MenuSaysForBlind => {
            "The disc's menu calls the only sound in your languages a track for blind viewers."
        }
    }
    .to_string()
}

/// The videos that a show's sheet proposes to leave out, `extras` that look like extras and `repeats` that play others.
fn left_out(extras: usize, repeats: usize) -> Option<String> {
    let looks = match extras {
        0 => None,
        1 => Some("1 video looks like an extra".to_string()),
        n => Some(format!("{n} videos look like extras")),
    };
    let plays = match (repeats, looks.is_some()) {
        (0, _) => None,
        (1, true) => Some("1 plays several episodes in a row".to_string()),
        (n, true) => Some(format!("{n} play several episodes in a row")),
        (1, false) => Some("1 video plays several episodes in a row".to_string()),
        (n, false) => Some(format!("{n} videos play several episodes in a row")),
    };
    let them = if extras + repeats == 1 { "it" } else { "them" };
    let found: Vec<String> = looks.into_iter().chain(plays).collect();
    (!found.is_empty()).then(|| format!("{}. lazymkv would leave {them} out.", found.join(", and ")))
}
