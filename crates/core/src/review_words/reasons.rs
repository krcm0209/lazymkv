//! Why a question is asked: the words of the facts of a sheet (the review page's design, parts 6.1 to 6.9).

use crate::decision::{MisnumberedEpisode, UnlistedEpisode};
use crate::keep::{MissingPass, Pass};
use crate::lookup::Kind;
use crate::menu::AudioRole;
use crate::plan::guards::{OffLength, ShortFilm};
use crate::plan::season::episode_numbers_text;
use crate::review::ReviewReason;
use crate::review_cuts::hours_and_minutes;
use crate::review_doc::{capitalised, DocTitle, ItemKind, PointKind, ReviewDoc};
use crate::review_facts::{Fact, NoOwnSound};
use crate::review_tv::{EXTRA, NOT_WANTED};

use super::{facts, kind_word, length, number, quoted, title_of, video, videos};

/// What `fact` says; None where another sentence says it: a reason beside its exact fact, a file in the way, which the
/// sign says, and that the movie is filed as it stands, which an answer says. A sentence that says "this video" is
/// about the one title of the fact and stands at that title. A fact that nobody knows here has a general sentence.
pub fn why(doc: &ReviewDoc, fact: &Fact) -> Option<String> {
    let said = match fact {
        Fact::Reason { reason, title } => {
            let title = title.as_deref();
            return (!is_said_already(doc, *reason, title)).then(|| reason_words(doc, *reason, title));
        }
        Fact::ShortMovie { held, long_enough } if long_enough.is_empty() => one_of_two_discs(*held),
        Fact::ShortMovie { held, long_enough } => too_short(doc, *held, long_enough),
        Fact::Unlisted { held, .. } => unlisted(doc, held),
        Fact::Misnumbered { held, taken, .. } => misnumbered(held, taken),
        Fact::LengthOff { held, .. } => off_length(held),
        Fact::OneName { titles } => {
            let which = videos(doc, titles).map_or_else(|| "Two videos".to_string(), |which| capitalised(&which));
            format!("{which} would have the same file name.")
        }
        Fact::FolderGone { name } => {
            format!("The folder {} is not in your library any more. Does it have its old name back?", quoted(name))
        }
        Fact::FoldersFound { count: 0 } | Fact::FilesAsItStands => return None,
        Fact::FoldersFound { count: 1 } => FOLDER_FOUND.to_string(),
        Fact::FoldersFound { count } => format!("Your library already has {count} folders that look like this one."),
        Fact::FoldersNotListed => FOLDER_LOOKED_FOR.to_string(),
        Fact::NoLibraryFolder { kind } => no_library_folder(*kind),
        Fact::NotCopied { count, kind } => return not_copied(doc, *count, *kind),
        Fact::NothingThere { .. } => "lazymkv tries again to put it there.".to_string(),
        Fact::NotMeasured { title, pass } => not_measured(doc, title, pass).to_string(),
        Fact::MenuOnMain { role, .. } => match role {
            Some(AudioRole::Commentary) => "The disc's menu calls the main sound track a commentary.",
            Some(AudioRole::AudioDescription) => {
                "The disc's menu calls the main sound track a track for blind viewers."
            }
            Some(AudioRole::Programme) | None => "The disc's menu points to another sound track as the main one.",
        }
        .to_string(),
        Fact::NoOwnSound { why, .. } => no_own_sound(doc, *why),
        Fact::CopiedWhole => "lazymkv copied the whole disc. Now it has to know which videos you want.".to_string(),
        Fact::LeftOpenIsExtra => "A video without an answer is kept as an extra.".to_string(),
        Fact::LeftOut { titles, plays_all } => return left_out(titles.len(), plays_all.len()),
        Fact::Other => "lazymkv was not sure enough to do this by itself. Please look it over.".to_string(),
    };
    Some(said)
}

const FOLDER_FOUND: &str = "Your library already has a folder that looks like this one.";
/// What "Look again" does, and what an approval does where the folders cannot be shown (design part 6.3).
pub(super) const FOLDER_LOOKED_FOR: &str = "lazymkv looks for the folder in your library again.";
const NO_SOUND_YOU_WANT: &str = "The disc has no sound in a language you want.";

/// The disc holds far less than the movie, and nothing else on it is long enough (design parts 6.1 and 6.4).
pub(super) fn one_of_two_discs(held: ShortFilm) -> String {
    let (here, whole) = (length(held.seconds), hours_and_minutes(held.runtime_min));
    format!("This disc holds {here} of a movie that runs {whole}. It may be one of two discs.")
}

pub(super) fn no_library_folder(kind: Kind) -> String {
    match kind {
        Kind::Movie => "There is no folder for movies yet.".to_string(),
        Kind::Tv => "There is no folder for shows yet.".to_string(),
    }
}

/// Whether the sheet says `reason` in another sentence: the exact fact for the same thing, or the sign of the question
/// about a file in the way.
fn is_said_already(doc: &ReviewDoc, reason: ReviewReason, title: Option<&str>) -> bool {
    let is_about = |other: &String| title.is_none_or(|title| title == other);
    let exact = |fact: &Fact| match (reason, fact) {
        (ReviewReason::FilmTooShort, Fact::ShortMovie { .. })
        | (ReviewReason::EpisodeUnlisted, Fact::Unlisted { .. })
        | (ReviewReason::EpisodeMisnumbered, Fact::Misnumbered { .. })
        | (ReviewReason::EpisodeLengthOff, Fact::LengthOff { .. }) => true,
        (ReviewReason::FolderFound, Fact::FoldersFound { count }) => *count > 0,
        (ReviewReason::FolderFound, Fact::FolderGone { .. } | Fact::FoldersNotListed) => true,
        (ReviewReason::NoWantedAudio, Fact::NoOwnSound { title, .. })
        | (ReviewReason::AudioReferenceUnclear, Fact::MenuOnMain { title, .. })
        | (ReviewReason::PathCollision, Fact::NothingThere { title }) => is_about(title),
        (ReviewReason::PathCollision, Fact::OneName { titles }) => title.is_none() || titles.iter().any(is_about),
        _ => false,
    };
    let on_the_sign = || {
        let mut questions = doc.points.iter().filter(|point| point.kind == PointKind::Collision && point.answerable);
        questions.any(|point| point.title_key.as_ref().is_some_and(is_about))
    };
    facts(doc).any(exact) || (reason == ReviewReason::PathCollision && on_the_sign())
}

/// The sentence of a reason alone.
fn reason_words(doc: &ReviewDoc, reason: ReviewReason, title: Option<&str>) -> String {
    let whose = kind_word(doc);
    // A title is named only where there are others.
    let which = title.filter(|_| doc.titles.len() > 1).and_then(|title| number(doc, title));
    // What the plan of a movie found says nothing true of a show's disc, but that its episodes are not known.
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
        ReviewReason::TvUnmapped if doc.titles.len() == 1 => "lazymkv does not know which episode this video is.",
        ReviewReason::TvUnmapped => "lazymkv does not know which episodes these videos are.",
        ReviewReason::TitleAmbiguous => {
            "Several videos look alike, or the likeliest one is much longer or shorter than the movie."
        }
        ReviewReason::FilmTooShort => "This disc holds much less than the whole movie.",
        ReviewReason::MultipleFeatures => {
            "More than one video looks like the movie. They may be different versions."
        }
        ReviewReason::UnnamedCut => {
            "One video looks like another version of the movie, but the disc does not say which."
        }
        ReviewReason::EpisodeUnlisted => "TMDb does not have an episode with one of these numbers.",
        ReviewReason::EpisodeMisnumbered => {
            "The name of an episode belongs to another number than the disc list gives."
        }
        ReviewReason::EpisodeLengthOff => "A video is much longer or shorter than its episode should be.",
        ReviewReason::OriginalLanguageMissing => {
            return format!("The disc has no sound in the {whose}'s original language.");
        }
        ReviewReason::NoWantedAudio => NO_SOUND_YOU_WANT,
        ReviewReason::AudioReferenceUnclear => {
            return format!("lazymkv is not sure which sound track is the {whose}'s own.");
        }
        ReviewReason::CommentaryDetected => {
            return format!("One sound track sounds like people talking about the {whose}.");
        }
        ReviewReason::SubtitleAmbiguous if is_one_track(doc, title) => {
            "lazymkv is not sure what one of the subtitle tracks is for."
        }
        ReviewReason::SubtitleAmbiguous => {
            return format!(
                "Two subtitle tracks do not say the same. lazymkv can't tell which one goes with the {whose}."
            );
        }
        ReviewReason::RememberedStreamsDiffer => {
            "You answered this disc before, but its tracks are different now. So lazymkv asks again."
        }
        ReviewReason::PathCollision => "There is already a file with this name.",
        ReviewReason::CopyHashErrors => "Parts of the copy are not right, so some picture or sound may be damaged.",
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

/// Whether the doubt about subtitles is about a single track, so that no two of them can be compared: the ones the
/// sheet marks as in doubt, else all that it asks about.
fn is_one_track(doc: &ReviewDoc, title: Option<&str>) -> bool {
    let Some(title) = title.and_then(|title| title_of(doc, title)) else { return false };
    let asked = || title.items.iter().filter(|item| item.kind == ItemKind::Subtitle);
    match asked().filter(|item| item.in_doubt).count() {
        0 => asked().count() == 1,
        in_doubt => in_doubt == 1,
    }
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
fn not_copied(doc: &ReviewDoc, count: u32, kind: Kind) -> Option<String> {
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
        _ if facts(doc).any(is_said) => return Some(format!("lazymkv took this disc for {taken_for}.")),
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
    let numbers = episode_numbers_text(missing);
    match (missing.len(), known.is_empty()) {
        (1, _) | (_, false) => format!("TMDb has no {numbers} {place}."),
        _ => format!("TMDb does not have all of {numbers} {place}."),
    }
}

fn misnumbered(held: &MisnumberedEpisode, taken: &[u32]) -> String {
    let (given, fitting) = (episode_numbers_text(&held.episodes), episode_numbers_text(&held.fitting));
    let said = format!("The disc list calls this {given}, but its name, {}, belongs to {fitting}.", quoted(&held.name));
    match taken {
        [] => said,
        _ => format!("{said} Another disc of the season already has {}.", episode_numbers_text(taken)),
    }
}

fn off_length(held: &OffLength) -> String {
    let numbers = capitalised(&episode_numbers_text(&held.episodes));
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
            "One track does not say its language. It is kept, since it may be the right one."
        }
        NoOwnSound::SomeWithoutLanguage => {
            "Some tracks do not say their language. They are kept, since one of them may be the right one."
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
