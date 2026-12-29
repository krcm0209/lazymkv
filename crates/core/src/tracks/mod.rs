//! The track rules of design spec 8.6 (audio), 8.7 (English subtitles) and 8.10 (track metadata in the final file).
//! Task 1 creates the module with `SubtitleRole`, the roles a kept English subtitle track holds, which Task 6's
//! review overrides need before the subtitle rule exists; Tasks 8, 9 and 11 add `pub mod audio;`,
//! `pub mod subtitle;` and `pub mod layout;`. Written from the spec (RP20); `SubtitleRole` is used by Tasks 6, 10,
//! 11, 13 and 18. `subtitle_name` names a subtitle track by its language and its role, and `SoundKind` says what a kept
//! audio track is when it is not the film's own sound (the what-to-keep design, parts 9.2 and 9.4). `Counts` is what
//! the file itself says of one track (the same design, part 10.2).

pub mod audio;
pub mod layout;
pub mod subtitle;

use crate::keep::Key;
use crate::lang::language_name;

/// The role of a kept subtitle track (spec 8.7 "Regular and SDH" and "Forced"; the what-to-keep design, part 9.4). The
/// derived order is 8.10's output order: forced, regular, SDH (subtitles for the deaf and hard of hearing), then the
/// two roles the design adds, which stand last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubtitleRole {
    /// The forced track, flagged forced (8.7 "Forced").
    Forced,
    /// The regular dialogue track (8.7 "Regular and SDH").
    Regular,
    /// The hearing-impaired dialogue track, flagged hearing-impaired (8.7 "Regular and SDH").
    Sdh,
    /// A track that is no dialogue, such as a written commentary (the what-to-keep design, part 9.4).
    Special,
    /// One more track of the same dialogue, or a short one that fits no other role (the same part).
    Further,
}

impl SubtitleRole {
    /// Every role, in 8.10's output order.
    pub const ALL: [SubtitleRole; 5] = [
        SubtitleRole::Forced, SubtitleRole::Regular, SubtitleRole::Sdh, SubtitleRole::Special, SubtitleRole::Further,
    ];

    /// The snake_case spelling, the same string serde writes. Spec 8.7, 8.10.
    pub fn as_str(self) -> &'static str {
        match self {
            SubtitleRole::Forced => "forced",
            SubtitleRole::Regular => "regular",
            SubtitleRole::Sdh => "sdh",
            SubtitleRole::Special => "special",
            SubtitleRole::Further => "further",
        }
    }
}

/// What a subtitle track is called: its language, then its kind unless it is the ordinary one, as 8.7's "English
/// (Forced)", "English" and "English (SDH)". A special track says "Commentary" only where `commentary` says that it is
/// one (KP2-R5); every other special track and a further one say "Other". A code that `lang::language_name` does not
/// know stands as the disc has it. The what-to-keep design, parts 9.2 and 9.4. The review sheet reads from the name
/// that a track counts as English (`review_doc::subtitle_language`), so a change of the names is made there too.
pub fn subtitle_name(language: Option<&str>, role: SubtitleRole, commentary: bool) -> String {
    let language = match language {
        Some(code) => language_name(code).unwrap_or(code),
        None => "Unknown language",
    };
    let kind = match role {
        SubtitleRole::Regular => return language.to_string(),
        SubtitleRole::Forced => "Forced",
        SubtitleRole::Sdh => "SDH",
        SubtitleRole::Special if commentary => "Commentary",
        SubtitleRole::Special | SubtitleRole::Further => "Other",
    };
    format!("{language} ({kind})")
}

/// What an audio track is when it is not the film's own sound (the what-to-keep design, parts 5.1 and 9.4). The order
/// of `ALL` is the one that names a track of several kinds (KP1-R7), then the simpler copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    /// The makers talk over the film.
    Commentary,
    /// A voice describes the picture for blind viewers.
    AudioDescription,
    /// Only the music.
    MusicOnly,
    /// Only the music and the effects.
    MusicAndEffects,
    /// The sound of the picture-in-picture window.
    PictureInPicture,
    /// The copy MakeMKV takes out of a better track.
    SimplerCopy,
}

impl SoundKind {
    /// Every kind, the first one naming a track of several kinds.
    pub const ALL: [SoundKind; 6] = [
        SoundKind::Commentary, SoundKind::AudioDescription, SoundKind::MusicOnly, SoundKind::MusicAndEffects,
        SoundKind::PictureInPicture, SoundKind::SimplerCopy,
    ];

    /// The snake_case spelling, the same string serde writes.
    pub fn as_str(self) -> &'static str {
        match self {
            SoundKind::Commentary => "commentary",
            SoundKind::AudioDescription => "audio_description",
            SoundKind::MusicOnly => "music_only",
            SoundKind::MusicAndEffects => "music_and_effects",
            SoundKind::PictureInPicture => "picture_in_picture",
            SoundKind::SimplerCopy => "simpler_copy",
        }
    }

    /// What a track of this kind is called. The what-to-keep design, part 9.4.
    pub fn name(self) -> &'static str {
        match self {
            SoundKind::Commentary => "Commentary",
            SoundKind::AudioDescription => "Audio description",
            SoundKind::MusicOnly => "Music only",
            SoundKind::MusicAndEffects => "Music and effects",
            SoundKind::PictureInPicture => "Picture in picture",
            SoundKind::SimplerCopy => "Simpler copy",
        }
    }

    /// The choice that says whether a track of this kind is kept. The what-to-keep design, part 5.1.
    pub fn key(self) -> Key {
        match self {
            SoundKind::Commentary => Key::Commentaries,
            SoundKind::AudioDescription => Key::SoundForBlind,
            SoundKind::MusicOnly | SoundKind::MusicAndEffects => Key::MusicOnly,
            SoundKind::PictureInPicture => Key::PictureInPicture,
            SoundKind::SimplerCopy => Key::SimplerCopy,
        }
    }
}

/// What the file says of one track: how many frames and bytes it has; None where the file does not say. MakeMKV writes
/// both, and `mkvmerge -J` reads them (`MkvTrack::counts`). The what-to-keep design, part 10.2.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub frames: Option<u64>,
    pub bytes: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// One role: its serde and as_str spelling, the name of an English track, and its place in ALL.
    fn role_is(role: SubtitleRole, text: &str, name: &str) {
        assert_eq!(role.as_str(), text);
        assert_eq!(subtitle_name(Some("eng"), role, false), name);
        assert_eq!(serde_json::to_value(role).unwrap(), Value::String(text.to_string()));
        assert_eq!(serde_json::from_value::<SubtitleRole>(Value::String(text.to_string())).unwrap(), role);
        assert!(SubtitleRole::ALL.contains(&role), "{text} is missing from ALL");
    }

    #[test]
    fn the_forced_role_is_spelled_forced_and_named_english_forced() {
        role_is(SubtitleRole::Forced, "forced", "English (Forced)");
    }

    #[test]
    fn the_regular_role_is_spelled_regular_and_named_english() {
        role_is(SubtitleRole::Regular, "regular", "English");
    }

    #[test]
    fn the_sdh_role_is_spelled_sdh_and_named_english_sdh() {
        role_is(SubtitleRole::Sdh, "sdh", "English (SDH)");
    }

    #[test]
    fn the_special_and_the_further_role_are_spelled_so_and_named_english_other() {
        role_is(SubtitleRole::Special, "special", "English (Other)");
        role_is(SubtitleRole::Further, "further", "English (Other)");
    }

    #[test]
    fn a_track_is_named_by_its_language_and_its_kind() {
        use SubtitleRole::*;
        for (language, role, commentary, name) in [
            (Some("deu"), Regular, false, "German"),
            (Some("ger"), Regular, false, "German"),
            (Some("deu"), Sdh, false, "German (SDH)"),
            (Some("deu"), Forced, false, "German (Forced)"),
            (Some("deu"), Special, true, "German (Commentary)"),
            (Some("deu"), Special, false, "German (Other)"),
            (Some("deu"), Further, false, "German (Other)"),
            // A code without a name stands as the disc has it.
            (Some("Qaa"), Regular, false, "Qaa"),
            (Some("Qaa"), Sdh, false, "Qaa (SDH)"),
            (None, Regular, false, "Unknown language"),
            (None, Forced, false, "Unknown language (Forced)"),
        ] {
            assert_eq!(subtitle_name(language, role, commentary), name, "{language:?} {role:?} {commentary}");
        }
    }

    #[test]
    fn the_roles_sort_in_8_10s_output_order_forced_regular_sdh() {
        use SubtitleRole::*;
        assert_eq!(SubtitleRole::ALL, [Forced, Regular, Sdh, Special, Further]);
        let mut roles = vec![Further, Sdh, Special, Forced, Regular];
        roles.sort();
        assert_eq!(roles, SubtitleRole::ALL);
        assert!(serde_json::from_value::<SubtitleRole>(Value::String("SDH".to_string())).is_err());
    }

    #[test]
    fn the_sound_kinds_are_spelled_named_and_governed_in_order() {
        use SoundKind::*;
        let kinds = [
            (Commentary, "commentary", "Commentary", Key::Commentaries),
            (AudioDescription, "audio_description", "Audio description", Key::SoundForBlind),
            (MusicOnly, "music_only", "Music only", Key::MusicOnly),
            (MusicAndEffects, "music_and_effects", "Music and effects", Key::MusicOnly),
            (PictureInPicture, "picture_in_picture", "Picture in picture", Key::PictureInPicture),
            (SimplerCopy, "simpler_copy", "Simpler copy", Key::SimplerCopy),
        ];
        assert_eq!(SoundKind::ALL, kinds.map(|(kind, ..)| kind));
        for (kind, text, name, key) in kinds {
            assert_eq!((kind.as_str(), kind.name(), kind.key()), (text, name, key));
            assert_eq!(serde_json::to_value(kind).unwrap(), Value::String(text.to_string()));
            assert_eq!(serde_json::from_value::<SoundKind>(Value::String(text.to_string())).unwrap(), kind);
        }
    }
}
