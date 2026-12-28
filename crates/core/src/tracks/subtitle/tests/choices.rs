//! Tests of the subtitle rule over the user's answers (the what-to-keep design, parts 5.2 and 9.2 to 9.4).

use super::roles::{bluray, facts, regular_events};
use super::*;
use crate::lang::wanted_languages;

#[test]
fn every_subtitle_reason_names_its_choice_or_says_why_not() {
    use Key::*;
    for (reason, key) in [
        (SubtitleDrop::OtherLanguage, &[SubtitleLanguages]),
        (SubtitleDrop::DirectorsComments, &[SpecialSubtitles]),
        (SubtitleDrop::OutsideDialogueGroup, &[SpecialSubtitles]),
        (SubtitleDrop::ExtraDialogueTrack, &[FurtherSubtitles]),
        (SubtitleDrop::Partial, &[FurtherSubtitles]),
        (SubtitleDrop::ExtraForced, &[FurtherSubtitles]),
        (SubtitleDrop::DerivedForcedOnlyUnused, &[FurtherSubtitles]),
        (SubtitleDrop::ClosedCaptionsUnused, &[FurtherSubtitles]),
        (SubtitleDrop::NotThatKind, &[SubtitlesForDeaf]),
        (SubtitleDrop::PartsOnly, &[ForeignParts]),
        (SubtitleDrop::SaidCommentary, &[SpecialSubtitles]),
    ] {
        assert_eq!(reason.choice(), Governs::Choice(key), "{reason:?}");
    }
    for reason in [
        SubtitleDrop::DerivedForcedOnlyEmpty,
        SubtitleDrop::NoEvents,
        SubtitleDrop::Remembered,
        SubtitleDrop::Reviewed,
    ] {
        assert!(matches!(reason.choice(), Governs::Fact(why) if !why.is_empty()), "{reason:?}");
    }
}

#[test]
fn a_subtitle_track_says_commentary_only_when_it_is_one() {
    let title = bluray(&[("video", "", 0), ("pgs", "eng", 0)]);
    let evidence = facts(vec![(1, regular_events())]);
    let decision = decide_subtitles(&title, &wanted_languages(None), &evidence, &today(), &Settings::default());
    let mut track = decision.kept[0].clone();
    assert!(!track.commentary);
    let own = serde_json::to_value(&track).unwrap();
    assert_eq!(own.get("commentary"), None);
    assert_eq!(serde_json::from_value::<SubtitleTrack>(own).unwrap(), track);
    track.commentary = true;
    assert_eq!(serde_json::to_value(&track).unwrap()["commentary"], json!(true));
}
