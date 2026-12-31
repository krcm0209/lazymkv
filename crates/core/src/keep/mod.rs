//! What is kept of a disc: the user's answers (the what-to-keep design, part 6) as the settings store them and as the
//! rules read them, today's rules as one set of those answers, the languages of one work in their order (part 9.2), the
//! measuring passes that a title needs with them (`passes`, part 10), and the rules of asking its questions (`asking`).
//! Pure: nothing here reads a file or a clock.

mod asking;
mod languages;
mod passes;
mod questions;
pub mod repeats;
mod say_back;
mod stored;
mod titles;

pub use asking::{
    answer_so_far, changed_elsewhere, choices, faults, label, stands_alone, still_possible, stored, with_choice, Choice,
};
pub use languages::{own_language, Languages};
pub use passes::{
    asked_about, counted_events, level_streams, menu_languages, passes, ChecksumsEntry, Due, Entry, FileTracks,
    LevelsEntry, MainIs, MissingPass, Pass, PassesFile, Sound, Standing, TitleFacts, PASSES_FILE, PASSES_FORM,
};
pub use questions::{questions, Offer, Page, Question, INTRO, NOT_YET, SET};
pub use say_back::say_back;
pub use stored::{Keep, News, Scope};
pub use titles::TitleRow;

use crate::settings::Settings;

/// Every key of the `keep` group, in the order of the design's part 6. Its JSON is `as_str`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    /// Everything on the disc, or what the other keys choose.
    Scope,
    SoundLanguages,
    /// Every track of a language, or one.
    SoundTracks,
    Commentaries,
    /// Sound with a voice that describes the picture.
    SoundForBlind,
    /// Sound with only the music, or only the music and the effects.
    MusicOnly,
    /// The sound of the small second picture.
    PictureInPicture,
    /// The copy MakeMKV takes out of a better sound track.
    SimplerCopy,
    /// The second of two sound tracks with the same packets.
    SameTrackTwice,
    /// The language whose sound plays first.
    FirstLanguage,
    /// Which track of a language plays first.
    FirstTrack,
    /// The subtitles that show by themselves when the film plays in another language.
    FirstSubtitles,
    SubtitleLanguages,
    /// Subtitles for the deaf, ordinary ones, or both.
    SubtitlesForDeaf,
    /// Subtitles for the parts in another language.
    ForeignParts,
    /// Subtitles that are no dialogue, such as a written commentary.
    SpecialSubtitles,
    /// More subtitles of the same dialogue, and short ones that fit no other kind.
    FurtherSubtitles,
    /// The versions of a film.
    Cuts,
    /// The titles of a disc that are not the film.
    Extras,
    #[serde(rename = "picture_3d")]
    Picture3d,
}

impl Key {
    /// Every key, in the order of the design's part 6.
    pub const ALL: [Key; 20] = [
        Key::Scope, Key::SoundLanguages, Key::SoundTracks, Key::Commentaries, Key::SoundForBlind, Key::MusicOnly,
        Key::PictureInPicture, Key::SimplerCopy, Key::SameTrackTwice, Key::FirstLanguage, Key::FirstTrack,
        Key::FirstSubtitles, Key::SubtitleLanguages, Key::SubtitlesForDeaf, Key::ForeignParts, Key::SpecialSubtitles,
        Key::FurtherSubtitles, Key::Cuts, Key::Extras, Key::Picture3d,
    ];

    /// The key's name in the `keep` group.
    pub fn as_str(self) -> &'static str {
        match self {
            Key::Scope => "scope",
            Key::SoundLanguages => "sound_languages",
            Key::SoundTracks => "sound_tracks",
            Key::Commentaries => "commentaries",
            Key::SoundForBlind => "sound_for_blind",
            Key::MusicOnly => "music_only",
            Key::PictureInPicture => "picture_in_picture",
            Key::SimplerCopy => "simpler_copy",
            Key::SameTrackTwice => "same_track_twice",
            Key::FirstLanguage => "first_language",
            Key::FirstTrack => "first_track",
            Key::FirstSubtitles => "first_subtitles",
            Key::SubtitleLanguages => "subtitle_languages",
            Key::SubtitlesForDeaf => "subtitles_for_deaf",
            Key::ForeignParts => "foreign_parts",
            Key::SpecialSubtitles => "special_subtitles",
            Key::FurtherSubtitles => "further_subtitles",
            Key::Cuts => "cuts",
            Key::Extras => "extras",
            Key::Picture3d => "picture_3d",
        }
    }
}

/// What decides over a reason for leaving something out (the what-to-keep design, part 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Governs {
    /// The user's choices under these keys.
    Choice(&'static [Key]),
    /// A fact about the disc, with why it is no taste.
    Fact(&'static str),
}

/// One language of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Language {
    /// The film's own language, `"own"`.
    Own,
    /// A three-letter code as `lang::norm_lang` gives it.
    Code(String),
}

/// `sound_languages`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundLanguages {
    Every,
    List(Vec<Language>),
}

/// `subtitle_languages`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubtitleLanguages {
    Every,
    None,
    List(Vec<Language>),
}

/// The answer to a question of "keep it" or "leave it out".
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeepOrLeave {
    Keep,
    LeaveOut,
}

/// `sound_tracks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundTracks {
    /// Every track of a language.
    Every,
    /// One track for each language, the one that would play first.
    First,
}

/// `first_track`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstTrack {
    /// The one with more channels.
    Speakers,
    /// The less compressed one, a lossless one before a lossy one.
    Quality,
}

/// `first_subtitles`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirstSubtitles {
    None,
    Language(Language),
}

/// `subtitles_for_deaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeafSubtitles {
    /// The ordinary ones and the ones for the deaf.
    Both,
    /// Only the ordinary ones, where a language has both.
    Ordinary,
    /// Only the ones for the deaf, where a language has both.
    ForDeaf,
}

/// `cuts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cuts {
    /// Every version of the film, each as a file of its own.
    Every,
    /// Only the longest version.
    Longest,
    /// Only the version shown in cinemas.
    Cinema,
}

/// The resolved answers (the what-to-keep design, part 6): one field for each key but `scope`, named as the key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answers {
    pub sound_languages: SoundLanguages,
    /// Every track of a kept language, or one for each.
    pub sound_tracks: SoundTracks,
    pub commentaries: KeepOrLeave,
    /// Sound with a voice that describes the picture.
    pub sound_for_blind: KeepOrLeave,
    /// Sound with only the music, or only the music and the effects.
    pub music_only: KeepOrLeave,
    /// The sound of the small second picture.
    pub picture_in_picture: KeepOrLeave,
    /// The copy MakeMKV takes out of a better sound track.
    pub simpler_copy: KeepOrLeave,
    /// The second of two sound tracks with the same packets.
    pub same_track_twice: KeepOrLeave,
    /// The language whose sound plays first, if it is kept.
    pub first_language: Language,
    /// Which track of a language plays first.
    pub first_track: FirstTrack,
    /// The subtitles that show by themselves when the film plays in another language.
    pub first_subtitles: FirstSubtitles,
    pub subtitle_languages: SubtitleLanguages,
    /// Which ones stay where a language has ordinary subtitles and ones for the deaf.
    pub subtitles_for_deaf: DeafSubtitles,
    /// Subtitles for the parts in another language.
    pub foreign_parts: KeepOrLeave,
    /// Subtitles that are no dialogue, such as a written commentary.
    pub special_subtitles: KeepOrLeave,
    /// More subtitles of the same dialogue, and short ones that fit no other kind.
    pub further_subtitles: KeepOrLeave,
    /// The versions of a film.
    pub cuts: Cuts,
    /// The titles of a disc that are not the film.
    pub extras: KeepOrLeave,
    pub picture_3d: KeepOrLeave,
    /// Whether these are the fixed rules from before the choices. Only `before_choices` sets it (KP1-R3).
    pub before_choices: bool,
}

impl Answers {
    /// The fixed rules from before the choices, with the two old settings, each on where it is missing (the
    /// what-to-keep design, part 6). For job folders written before the change, replays and golden files; never for a
    /// new job.
    pub fn before_choices(settings: &Settings) -> Answers {
        let english = || Language::Code("eng".to_string());
        Answers {
            sound_languages: SoundLanguages::List(vec![Language::Own, english()]),
            sound_tracks: SoundTracks::Every,
            commentaries: KeepOrLeave::LeaveOut,
            sound_for_blind: KeepOrLeave::LeaveOut,
            music_only: KeepOrLeave::LeaveOut,
            picture_in_picture: KeepOrLeave::LeaveOut,
            simpler_copy: KeepOrLeave::LeaveOut,
            same_track_twice: KeepOrLeave::LeaveOut,
            first_language: match settings.original_language_first {
                Some(false) => english(),
                Some(true) | None => Language::Own,
            },
            first_track: match settings.prefer_most_channels {
                Some(false) => FirstTrack::Quality,
                Some(true) | None => FirstTrack::Speakers,
            },
            first_subtitles: FirstSubtitles::Language(english()),
            subtitle_languages: SubtitleLanguages::List(vec![english()]),
            subtitles_for_deaf: DeafSubtitles::Both,
            foreign_parts: KeepOrLeave::Keep,
            special_subtitles: KeepOrLeave::LeaveOut,
            further_subtitles: KeepOrLeave::LeaveOut,
            cuts: Cuts::Every,
            extras: KeepOrLeave::LeaveOut,
            picture_3d: KeepOrLeave::LeaveOut,
            before_choices: true,
        }
    }

    /// The answer to a question of "keep it" or "leave it out"; None for a key of another kind.
    pub fn keeps(&self, key: Key) -> Option<bool> {
        let answer = match key {
            Key::Commentaries => self.commentaries,
            Key::SoundForBlind => self.sound_for_blind,
            Key::MusicOnly => self.music_only,
            Key::PictureInPicture => self.picture_in_picture,
            Key::SimplerCopy => self.simpler_copy,
            Key::SameTrackTwice => self.same_track_twice,
            Key::ForeignParts => self.foreign_parts,
            Key::SpecialSubtitles => self.special_subtitles,
            Key::FurtherSubtitles => self.further_subtitles,
            Key::Extras => self.extras,
            Key::Picture3d => self.picture_3d,
            Key::Scope
            | Key::SoundLanguages
            | Key::SoundTracks
            | Key::FirstLanguage
            | Key::FirstTrack
            | Key::FirstSubtitles
            | Key::SubtitleLanguages
            | Key::SubtitlesForDeaf
            | Key::Cuts => return None,
        };
        Some(answer == KeepOrLeave::Keep)
    }
}

/// The owner's rules from before the choices, given as answers: what `Answers::before_choices` holds by default, but as
/// a group whose every shown question is answered. For tests.
#[cfg(any(test, feature = "testsupport"))]
pub fn todays_answers() -> Keep {
    let english = || Language::Code("eng".to_string());
    Keep {
        scope: Some(Scope::Choose),
        sound_languages: Some(SoundLanguages::List(vec![Language::Own, english()])),
        sound_tracks: Some(SoundTracks::Every),
        commentaries: Some(KeepOrLeave::LeaveOut),
        sound_for_blind: Some(KeepOrLeave::LeaveOut),
        music_only: Some(KeepOrLeave::LeaveOut),
        picture_in_picture: Some(KeepOrLeave::LeaveOut),
        simpler_copy: Some(KeepOrLeave::LeaveOut),
        same_track_twice: Some(KeepOrLeave::LeaveOut),
        first_language: Some(Language::Own),
        first_track: Some(FirstTrack::Speakers),
        first_subtitles: Some(FirstSubtitles::Language(english())),
        subtitle_languages: Some(SubtitleLanguages::List(vec![english()])),
        subtitles_for_deaf: Some(DeafSubtitles::Both),
        foreign_parts: Some(KeepOrLeave::Keep),
        special_subtitles: Some(KeepOrLeave::LeaveOut),
        further_subtitles: Some(KeepOrLeave::LeaveOut),
        cuts: Some(Cuts::Every),
        extras: Some(KeepOrLeave::LeaveOut),
        picture_3d: None,
        asked: Some(SET),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_the_design_s_twenty_in_order() {
        assert_eq!(
            Key::ALL.map(Key::as_str),
            [
                "scope", "sound_languages", "sound_tracks", "commentaries", "sound_for_blind", "music_only",
                "picture_in_picture", "simpler_copy", "same_track_twice", "first_language", "first_track",
                "first_subtitles", "subtitle_languages", "subtitles_for_deaf", "foreign_parts", "special_subtitles",
                "further_subtitles", "cuts", "extras", "picture_3d",
            ]
        );
    }

    #[test]
    fn before_choices_is_today_s_rules() {
        let today = Answers::before_choices(&Settings::default());
        assert_eq!(today.sound_languages, SoundLanguages::List(vec![Language::Own, Language::Code("eng".into())]));
        assert_eq!(today.sound_tracks, SoundTracks::Every);
        for key in [
            Key::Commentaries, Key::SoundForBlind, Key::MusicOnly, Key::PictureInPicture, Key::SimplerCopy,
            Key::SameTrackTwice, Key::SpecialSubtitles, Key::FurtherSubtitles, Key::Extras, Key::Picture3d,
        ] {
            assert_eq!(today.keeps(key), Some(false), "{}", key.as_str());
        }
        assert_eq!(today.keeps(Key::ForeignParts), Some(true));
        assert_eq!(today.keeps(Key::Cuts), None);
        assert_eq!((today.first_language, today.first_track), (Language::Own, FirstTrack::Speakers));
        assert_eq!(today.first_subtitles, FirstSubtitles::Language(Language::Code("eng".into())));
        assert_eq!(today.subtitle_languages, SubtitleLanguages::List(vec![Language::Code("eng".into())]));
        assert_eq!((today.subtitles_for_deaf, today.cuts), (DeafSubtitles::Both, Cuts::Every));
        assert!(today.before_choices);
        let off = Some(false);
        let other = Settings { prefer_most_channels: off, original_language_first: off, ..Settings::default() };
        let other = Answers::before_choices(&other);
        assert_eq!((other.first_language, other.first_track), (Language::Code("eng".into()), FirstTrack::Quality));
    }
}
