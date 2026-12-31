//! A sound or subtitle track in words: which one it is and what becomes of it (the review page's design, parts 6.5, 6.6
//! and 7).

use crate::disc::StreamKind;
use crate::lang::{is_no_language, language_name};
use crate::lookup::DescriptionKind;
use crate::menu::AudioRole;
use crate::review_doc::thousands;
use crate::review_facts::{Became, DocTrack};
use crate::tracks::audio::AudioDrop;
use crate::tracks::subtitle::SubtitleDrop;
use crate::tracks::{SoundKind, SubtitleRole};

/// One track in words. Def: the review page's answers, task 9. Use: the desktop app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackText {
    /// "English, for 8 speakers" or "English, 1,224 lines".
    pub name: String,
    /// What becomes of it, in one or two sentences.
    pub became: String,
}

/// `track` in words, as the sheet has it. What became of it is what lazymkv decided for the job's own movie or show. On
/// a sheet for another one, or after an answer about the track, that is no longer what will happen: the page then does
/// not show it. A track does not say whether it is a movie's, so the words fit both.
pub fn track(track: &DocTrack) -> TrackText {
    TrackText { name: name(track), became: became(track) }
}

/// The language and the size. Nothing is said of the lines of subtitles that are left out: nobody counted them.
pub(super) fn name(track: &DocTrack) -> String {
    let language = match track.language.as_deref().filter(|code| !is_no_language(Some(code))) {
        Some(code) => language_name(code).unwrap_or("A language lazymkv does not know"),
        None => "No language given",
    };
    let size = match track.kind {
        StreamKind::Subtitles => track.lines.map(|lines| match lines {
            1 => "1 line".to_string(),
            n => format!("{} lines", thousands(n)),
        }),
        StreamKind::Audio | StreamKind::Video => track.channels.map(|channels| match channels {
            1 => "for 1 speaker".to_string(),
            n => format!("for {n} speakers"),
        }),
    };
    size.map_or_else(|| language.to_string(), |size| format!("{language}, {size}"))
}

/// What becomes of it. How a kept track was recognised is not said, nor who decided: the page shows that by the answer
/// that is chosen.
fn became(track: &DocTrack) -> String {
    let left_out = |why: &str| format!("It is left out. {why}");
    let kept = match &track.became {
        Became::KeptSound { kind } => kept_sound(*kind),
        Became::KeptSubtitles { role, commentary, .. } => kept_subtitles(*role, *commentary),
        Became::LeftOutSound { why, .. } => return left_out(sound_left_out(why)),
        Became::LeftOutSubtitles { why, role, .. } => return left_out(subtitles_left_out(why, *role)),
        Became::Other => return "lazymkv can't tell what becomes of it.".to_string(),
    };
    let is_own_sound = matches!(track.became, Became::KeptSound { kind: None });
    match (track.first, track.kind) {
        (false, _) => kept.to_string(),
        // The design's words for the movie's own sound.
        (true, _) if is_own_sound => "It plays first.".to_string(),
        (true, StreamKind::Subtitles) => format!("{kept} The player turns it on by itself."),
        (true, _) => format!("{kept} It plays first."),
    }
}

pub(super) fn kept_sound(kind: Option<SoundKind>) -> &'static str {
    match kind {
        None => "It is kept.",
        Some(SoundKind::Commentary) => "It is kept as a commentary.",
        Some(SoundKind::AudioDescription) => "It is kept as a track for blind viewers.",
        Some(SoundKind::MusicOnly) => "It is kept. It has only the music.",
        Some(SoundKind::MusicAndEffects) => "It is kept. It has the music and the effects without the voices.",
        Some(SoundKind::PictureInPicture) => {
            "It is kept. It belongs to a small second picture that can be shown inside the video."
        }
        Some(SoundKind::SimplerCopy) => "It is kept. It is a simpler copy of another sound track.",
    }
}

pub(super) fn kept_subtitles(role: SubtitleRole, commentary: bool) -> &'static str {
    match role {
        SubtitleRole::Regular => "It is kept as the usual subtitles.",
        SubtitleRole::Sdh => "It is kept as subtitles for the deaf and hard of hearing.",
        SubtitleRole::Forced => "It is kept only for the parts where people speak another language.",
        SubtitleRole::Special if commentary => "It is kept as a commentary.",
        SubtitleRole::Special | SubtitleRole::Further => "It is kept as further subtitles.",
    }
}

const MARKED_COMMENTARY: &str = "The disc marks it as a commentary.";
const SAID_COMMENTARY: &str = "You said that it is a commentary.";
const AS_THE_LAST_TIME: &str = "It was left out the last time too.";
const YOUR_CHOICE: &str = "You chose that.";

fn sound_left_out(why: &AudioDrop) -> &'static str {
    match why {
        AudioDrop::Derived => "It is a simpler copy of another sound track.",
        // The bits 1 and 2 are two kinds of commentary, and 4 is a description of the picture.
        AudioDrop::Flagged { flags } => match (flags & 3 != 0, flags & 4 != 0) {
            (true, true) => "The disc marks it as a commentary and as a track for blind viewers.",
            (false, true) => "The disc marks it as a track for blind viewers.",
            (true, false) | (false, false) => MARKED_COMMENTARY,
        },
        AudioDrop::Secondary => "It belongs to a small second picture that can be shown inside the video.",
        AudioDrop::Duplicate { .. } => "Another sound track is exactly the same.",
        AudioDrop::Described { kind } => match kind {
            DescriptionKind::Commentary => "The disc list calls it a commentary.",
            DescriptionKind::AudioDescription => "The disc list calls it a track for blind viewers.",
            DescriptionKind::IsolatedScore => "The disc list says that it has only the music.",
            DescriptionKind::MusicAndEffects => {
                "The disc list says that it has the music and the effects without the voices."
            }
            // Neither is a reason to leave sound out.
            DescriptionKind::Sdh | DescriptionKind::Dialogue => "The disc list says what it is.",
        },
        AudioDrop::UnwantedLanguage => "It is not in a language you want.",
        AudioDrop::Remembered => AS_THE_LAST_TIME,
        AudioDrop::Reviewed => YOUR_CHOICE,
        AudioDrop::Menu { role } => match role {
            AudioRole::Commentary => "The disc's menu calls it a commentary.",
            AudioRole::AudioDescription => "The disc's menu calls it a track for blind viewers.",
            // Never a reason to leave it out.
            AudioRole::Programme => "The disc's menu says what it is.",
        },
        AudioDrop::NotFirst => "You keep one sound track for each language.",
        AudioDrop::SaidCommentary => SAID_COMMENTARY,
    }
}

/// `role`: what the track is, where that alone is the reason. Which tracks stay depends on the answers too, so a reason
/// that there is another track does not say that it is kept.
fn subtitles_left_out(why: &SubtitleDrop, role: Option<SubtitleRole>) -> &'static str {
    match why {
        // Every track is one, when no subtitles are wanted.
        SubtitleDrop::OtherLanguage => "You do not keep subtitles in this language.",
        SubtitleDrop::DerivedForcedOnlyEmpty | SubtitleDrop::NoEvents => "lazymkv found no lines in it.",
        SubtitleDrop::DerivedForcedOnlyUnused => {
            "It has only the lines for the parts where people speak another language, taken from another track."
        }
        SubtitleDrop::DirectorsComments => MARKED_COMMENTARY,
        // Its timing says so, or the disc list, and then nobody compared its lines.
        SubtitleDrop::OutsideDialogueGroup => "It seems to be a commentary, not what the people in the video say.",
        SubtitleDrop::Partial => "It has far fewer lines than another track.",
        SubtitleDrop::ExtraDialogueTrack => "The disc has other subtitle tracks like it.",
        SubtitleDrop::ExtraForced => "The disc has another track for the parts where people speak another language.",
        SubtitleDrop::ClosedCaptionsUnused => "The disc has another track for the deaf and hard of hearing.",
        SubtitleDrop::Remembered => AS_THE_LAST_TIME,
        SubtitleDrop::Reviewed => YOUR_CHOICE,
        SubtitleDrop::NotThatKind => match role {
            Some(SubtitleRole::Sdh) => "It is for the deaf and hard of hearing, and you keep the usual subtitles.",
            Some(SubtitleRole::Regular) => {
                "It has the usual subtitles, and you keep the ones for the deaf and hard of hearing."
            }
            _ => "You keep one kind of subtitles for each language, and this is the other kind.",
        },
        SubtitleDrop::PartsOnly => {
            "It is only for the parts where people speak another language, and you leave those out."
        }
        SubtitleDrop::SaidCommentary => SAID_COMMENTARY,
    }
}
