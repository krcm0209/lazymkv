//! Tests of the sound rule over the user's answers (the what-to-keep design, parts 5.1, 9.2 and 9.4).

use super::*;

#[test]
fn every_reason_names_its_choice_or_says_why_it_is_no_matter_of_taste() {
    use Key::*;
    let described = |kind| AudioDrop::Described { kind };
    let menu = |role| AudioDrop::Menu { role };
    for (reason, keys) in [
        (AudioDrop::Derived, &[SimplerCopy][..]),
        (AudioDrop::Flagged { flags: 1 }, &[Commentaries]),
        (AudioDrop::Flagged { flags: 2 }, &[Commentaries]),
        (AudioDrop::Flagged { flags: 4 }, &[SoundForBlind]),
        (AudioDrop::Flagged { flags: 5 }, &[Commentaries, SoundForBlind]),
        (AudioDrop::Secondary, &[PictureInPicture]),
        (AudioDrop::Duplicate { of: 1 }, &[SameTrackTwice]),
        (described(DescriptionKind::Commentary), &[Commentaries]),
        (described(DescriptionKind::AudioDescription), &[SoundForBlind]),
        (described(DescriptionKind::IsolatedScore), &[MusicOnly]),
        (described(DescriptionKind::MusicAndEffects), &[MusicOnly]),
        (AudioDrop::UnwantedLanguage, &[SoundLanguages]),
        (AudioDrop::NotFirst, &[SoundTracks]),
        (AudioDrop::SaidCommentary, &[Commentaries]),
        (menu(AudioRole::Commentary), &[Commentaries]),
        (menu(AudioRole::AudioDescription), &[SoundForBlind]),
    ] {
        assert_eq!(reason.choice(), Governs::Choice(keys), "{reason:?}");
    }
    for reason in [AudioDrop::Remembered, AudioDrop::Reviewed] {
        assert!(matches!(reason.choice(), Governs::Fact(why) if !why.is_empty()), "{reason:?}");
    }
}

#[test]
fn a_track_s_kind_is_written_only_when_it_has_one() {
    let mut track = decide(&verdict_title(), Some("en")).kept.remove(0);
    assert_eq!(track.kind, None);
    let own = serde_json::to_value(&track).unwrap();
    assert_eq!(own.get("kind"), None);
    assert_eq!(serde_json::from_value::<AudioTrack>(own).unwrap(), track);
    track.kind = Some(SoundKind::AudioDescription);
    assert_eq!(serde_json::to_value(&track).unwrap()["kind"], json!("audio_description"));
}
