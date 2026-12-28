//! Tests of the subtitle rule over the user's answers (the what-to-keep design, parts 5.2 and 9.2 to 9.4).

use super::roles::{
    between_events, bluray, described_second, dvd, facts, kept_roles, regular_events, sdh_events, times,
};
use super::*;
use crate::keep::{DeafSubtitles, FirstSubtitles, KeepOrLeave, Language, SubtitleLanguages};
use crate::lang::{language_name, wanted_languages};
use crate::review::{Note, ReviewReason};
use crate::subtitle::text::{Decision, Role};
use crate::tracks::audio::{decide_audio, AudioFacts};
use crate::tracks::layout::layout;

const VIDEO: (&str, &str, u32) = ("video", "", 0);
const ENGLISH: (&str, &str, u32) = ("pgs", "eng", 0);
const GERMAN: (&str, &str, u32) = ("pgs", "deu", 0);
const NAMELESS: (&str, &str, u32) = ("pgs", "und", 0);

/// Every language, English first and shown by itself, and every kind kept.
fn everything() -> Answers {
    Answers {
        first_subtitles: FirstSubtitles::Language(code("eng")),
        subtitle_languages: SubtitleLanguages::Every,
        subtitles_for_deaf: DeafSubtitles::Both,
        foreign_parts: KeepOrLeave::Keep,
        special_subtitles: KeepOrLeave::Keep,
        further_subtitles: KeepOrLeave::Keep,
        before_choices: false,
        ..today()
    }
}

/// `everything()` with an edit.
fn chosen(edit: impl FnOnce(&mut Answers)) -> Answers {
    let mut answers = everything();
    edit(&mut answers);
    answers
}

fn code(code: &str) -> Language {
    Language::Code(code.to_string())
}

/// A list of languages, each given by its code.
fn list(codes: &[&str]) -> SubtitleLanguages {
    SubtitleLanguages::List(codes.iter().map(|three| code(three)).collect())
}

/// The decision with these answers, for a work whose original language nobody knows.
fn decide(title: &Title, facts: &SubtitleFacts<'_>, answers: &Answers) -> SubtitleDecision {
    decide_subtitles(title, &wanted_languages(None), facts, answers, &Settings::default())
}

/// The kept tracks with their names, in final order.
fn names(decision: &SubtitleDecision) -> Vec<(u32, &str)> {
    decision.kept.iter().map(|track| (track.stream, track.name.as_str())).collect()
}

/// The kept streams, in final order.
fn streams(decision: &SubtitleDecision) -> Vec<u32> {
    decision.kept.iter().map(|track| track.stream).collect()
}

/// 800 events, none of them at the time of one of `regular_events` or `sdh_events`.
fn other_events() -> Vec<f64> {
    times(800, 12.5, 6.0)
}

/// `regular_events` and 100 more: a third track of the same dialogue, between `regular_events` and `sdh_events` in
/// length.
fn third_events() -> Vec<f64> {
    times(1100, 10.0, 6.0)
}

/// The text rule's decision for one stream, without a review.
fn read_as(role: Role) -> Decision {
    Decision { role, review: None, note: None }
}

/// TheDiscDB's record of `title`, which describes these streams so.
fn record_of(title: &Title, described: &[(u32, &str)]) -> DiscDbTitle {
    let tracks: Vec<Value> = title
        .streams
        .iter()
        .map(|stream| {
            let video = stream.kind == StreamKind::Video;
            let description = described.iter().find(|(number, _)| *number == stream.number).map(|(_, text)| *text);
            json!({"index": stream.number, "type": if video { "Video" } else { "Subtitles" }, "name": stream.codec_long,
                   "language_code": stream.language, "language": stream.language.as_deref().and_then(language_name),
                   "description": description})
        })
        .collect();
    serde_json::from_value(json!({"index": 0, "tracks": tracks})).unwrap()
}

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

#[test]
fn special_and_further_tracks_stand_last_with_their_names() {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH, ENGLISH, GERMAN]);
    let evidence =
        facts(vec![(1, other_events()), (2, regular_events()), (3, sdh_events()), (4, third_events())]);
    let decision = decide(&title, &evidence, &everything());
    assert_eq!(
        names(&decision),
        [(2, "English"), (3, "English (SDH)"), (5, "German"), (1, "English (Other)"), (4, "English (Other)")]
    );
    assert_eq!(
        kept_roles(&decision)[2..],
        [
            (5, SubtitleRole::Regular, "no_mark".to_string()),
            (1, SubtitleRole::Special, "alignment".to_string()),
            (4, SubtitleRole::Further, "alignment".to_string()),
        ]
    );
    assert!(decision.kept.iter().all(|track| !track.commentary && !track.forced));
    assert_eq!(decision.dropped, []);
    let decision = decide(&title, &evidence, &today());
    assert_eq!(streams(&decision), [2, 3]);
    assert!(decision.dropped.contains(&(5, SubtitleDrop::OtherLanguage)));
}

#[test]
fn a_commentary_that_is_named_as_one_says_so() {
    let named = |title: &Title, evidence: &SubtitleFacts<'_>, stream: u32, by: &str| {
        let decision = decide(title, evidence, &everything());
        let track = decision.kept.last().unwrap();
        assert_eq!((track.stream, track.role, track.commentary), (stream, SubtitleRole::Special, true), "{by}");
        assert_eq!((track.name.as_str(), track.decided_by.as_str()), ("English (Commentary)", by));
    };
    // The DVD's flag 1.
    let flagged = dvd(&[VIDEO, ("vobsub", "eng", 0), ("vobsub", "eng", 1)]);
    named(&flagged, &facts(vec![(1, regular_events()), (2, other_events())]), 2, "flag");
    // TheDiscDB's description.
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let record = described_second("Commentary Subtitles");
    let evidence = facts(vec![(1, regular_events()), (2, other_events())]);
    named(&two, &SubtitleFacts { discdb: Some(&record), ..evidence }, 2, "description");
    // The words of a track that is outside the dialogue by its timing. The timing alone does not say so.
    let three = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events()), (3, other_events())]);
    assert_eq!(names(&decide(&three, &evidence, &everything()))[2], (3, "English (Other)"));
    let text = BTreeMap::from([(1, read_as(Role::Regular)), (2, read_as(Role::Sdh)), (3, read_as(Role::Drop))]);
    let read = SubtitleFacts { text: Some(&text), ..evidence.clone() };
    named(&three, &read, 3, "alignment");
    // No text of the title is used while one of its streams is unread.
    let unread = SubtitleFacts { unread: BTreeMap::from([(1, "no packets".to_string())]), ..read };
    assert_eq!(names(&decide(&three, &unread, &everything()))[2], (3, "English (Other)"));
}

#[test]
fn one_kind_of_dialogue_is_kept_when_the_language_has_both() {
    let ordinary = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    let for_deaf = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::ForDeaf);
    let both = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    for (answers, kept, left_out) in [(&ordinary, 1, 2), (&for_deaf, 2, 1)] {
        let decision = decide(&both, &evidence, answers);
        assert_eq!(streams(&decision), [kept]);
        assert_eq!(decision.dropped, [(left_out, SubtitleDrop::NotThatKind)]);
    }
    let one = bluray(&[VIDEO, ENGLISH]);
    let captions = dvd(&[VIDEO, ("cc", "eng", 0)]);
    // A language's own tracks count, not those of another one.
    let two_languages = dvd(&[VIDEO, ("vobsub", "deu", 0), ("cc", "eng", 0)]);
    for answers in [&ordinary, &for_deaf] {
        assert_eq!(names(&decide(&one, &SubtitleFacts::default(), answers)), [(1, "English")]);
        assert_eq!(names(&decide(&captions, &SubtitleFacts::default(), answers)), [(1, "English (SDH)")]);
        assert_eq!(streams(&decide(&two_languages, &SubtitleFacts::default(), answers)), [2, 1]);
    }
    // A full track that 8.7 keeps in doubt stays beside one for the deaf.
    let (a, b) = between_events();
    let record = record_of(&both, &[(1, "English SDH")]);
    let doubtful = SubtitleFacts { discdb: Some(&record), ..facts(vec![(1, a), (2, b)]) };
    assert_eq!(names(&decide(&both, &doubtful, &for_deaf)), [(2, "English"), (1, "English (SDH)")]);
}

#[test]
fn a_language_nobody_measured_loses_only_marked_tracks() {
    // German: a plain track, one that TheDiscDB calls SDH, and one that MakeMKV removed as empty.
    let title = bluray(&[VIDEO, ENGLISH, GERMAN, GERMAN, GERMAN]);
    let record = record_of(&title, &[(3, "German SDH")]);
    let evidence = SubtitleFacts {
        discdb: Some(&record),
        removed: BTreeSet::from([4]),
        ..facts(vec![(1, regular_events())])
    };
    let answers = |kind| {
        chosen(|answers| {
            answers.subtitle_languages = list(&["eng", "deu"]);
            answers.subtitles_for_deaf = kind;
        })
    };
    let decision = decide(&title, &evidence, &answers(DeafSubtitles::Ordinary));
    assert_eq!(names(&decision), [(1, "English"), (2, "German")]);
    assert_eq!(decision.dropped, [(3, SubtitleDrop::NotThatKind), (4, SubtitleDrop::NoEvents)]);
    assert_eq!((decision.case, decision.confidence, decision.reviews), (SubtitleCase::OneFull, 0.90, vec![]));
    let decision = decide(&title, &evidence, &answers(DeafSubtitles::ForDeaf));
    assert_eq!(names(&decision), [(1, "English"), (2, "German"), (3, "German (SDH)")]);
    assert_eq!(decision.dropped, [(4, SubtitleDrop::NoEvents)]);
    // A track that TheDiscDB calls dialogue is an ordinary one.
    let record = record_of(&title, &[(2, "German"), (3, "German SDH")]);
    let evidence = SubtitleFacts { discdb: Some(&record), ..evidence };
    let decision = decide(&title, &evidence, &answers(DeafSubtitles::ForDeaf));
    assert_eq!(names(&decision), [(1, "English"), (3, "German (SDH)")]);
    assert_eq!(decision.dropped, [(2, SubtitleDrop::NotThatKind), (4, SubtitleDrop::NoEvents)]);
}

#[test]
fn the_marks_say_what_a_track_in_another_language_is() {
    let title = dvd(&[
        VIDEO,
        ("vobsub", "deu", 0),
        ("vobsub", "deu", 1),
        ("cc", "deu", 0),
        ("vobsub", "deu", 4096),
        ("vobsub", "deu", 6144),
    ]);
    let evidence = SubtitleFacts { removed: BTreeSet::from([5]), ..SubtitleFacts::default() };
    let decision = decide(&title, &evidence, &everything());
    assert_eq!(
        kept_roles(&decision),
        [
            (4, SubtitleRole::Forced, "flag".to_string()),
            (1, SubtitleRole::Regular, "no_mark".to_string()),
            (3, SubtitleRole::Sdh, "closed_captions".to_string()),
            (2, SubtitleRole::Special, "flag".to_string()),
        ]
    );
    assert_eq!(names(&decision)[3], (2, "German (Commentary)"));
    assert!(decision.kept[2].closed_captions && decision.kept[2].hearing_impaired);
    assert_eq!(decision.dropped, [(5, SubtitleDrop::DerivedForcedOnlyEmpty)]);
    // Beside TheDiscDB's SDH the captions are a further track; its commentary is one without a flag.
    let record = record_of(&title, &[(1, "SDH"), (4, "Commentary")]);
    let described = SubtitleFacts { discdb: Some(&record), ..SubtitleFacts::default() };
    let decision = decide(&title, &described, &everything());
    assert_eq!(
        kept_roles(&decision),
        [
            (5, SubtitleRole::Forced, "flag".to_string()),
            (1, SubtitleRole::Sdh, "description".to_string()),
            (2, SubtitleRole::Special, "flag".to_string()),
            (4, SubtitleRole::Special, "description".to_string()),
            (3, SubtitleRole::Further, "closed_captions".to_string()),
        ]
    );
    assert!(decision.kept[3].commentary);
    // What is left out keeps the reason that says what it is.
    let least = chosen(|answers| {
        answers.special_subtitles = KeepOrLeave::LeaveOut;
        answers.further_subtitles = KeepOrLeave::LeaveOut;
    });
    assert_eq!(
        decide(&title, &described, &least).dropped,
        [
            (2, SubtitleDrop::DirectorsComments),
            (3, SubtitleDrop::ClosedCaptionsUnused),
            (4, SubtitleDrop::OutsideDialogueGroup),
        ]
    );
}

#[test]
fn parts_in_another_language_follow_their_answers() {
    let no_further = chosen(|answers| answers.further_subtitles = KeepOrLeave::LeaveOut);
    let no_parts = chosen(|answers| answers.foreign_parts = KeepOrLeave::LeaveOut);
    let nothing = SubtitleFacts::default();
    let german = bluray(&[VIDEO, GERMAN, ("pgs", "deu", 6144), ("pgs", "deu", 6144)]);
    let decision = decide(&german, &nothing, &everything());
    assert_eq!(names(&decision), [(2, "German (Forced)"), (1, "German"), (3, "German (Other)")]);
    assert_eq!(decision.kept.iter().map(|track| track.role).last(), Some(SubtitleRole::Further));
    assert_eq!(decision.kept.iter().map(|track| track.forced).collect::<Vec<_>>(), [true, false, false]);
    assert_eq!(decision.kept.iter().map(|track| track.parent).collect::<Vec<_>>(), [Some(1), None, Some(1)]);
    let decision = decide(&german, &nothing, &no_further);
    assert_eq!(streams(&decision), [2, 1]);
    assert_eq!(decision.dropped, [(3, SubtitleDrop::DerivedForcedOnlyUnused)]);
    let decision = decide(&german, &nothing, &no_parts);
    assert_eq!(streams(&decision), [1]);
    assert_eq!(decision.dropped, [(2, SubtitleDrop::PartsOnly), (3, SubtitleDrop::PartsOnly)]);
    // One made from another track goes before one that is only flagged.
    let flagged = dvd(&[VIDEO, ("vobsub", "deu", 4096), ("vobsub", "deu", 0), ("vobsub", "deu", 6144)]);
    let decision = decide(&flagged, &nothing, &no_further);
    assert_eq!(streams(&decision), [3, 2]);
    assert_eq!(decision.dropped, [(1, SubtitleDrop::ExtraForced)]);
    // English ones, which 8.7 picks by its counts.
    let english = bluray(&[VIDEO, ENGLISH, ("pgs", "eng", 6144), ENGLISH]);
    let evidence = facts(vec![(1, regular_events()), (2, times(20, 100.0, 60.0)), (3, times(30, 95.0, 60.0))]);
    assert_eq!(
        names(&decide(&english, &evidence, &everything())),
        [(2, "English (Forced)"), (1, "English"), (3, "English (Other)")]
    );
    assert_eq!(decide(&english, &evidence, &no_further).dropped, [(3, SubtitleDrop::ExtraForced)]);
    assert_eq!(
        decide(&english, &evidence, &no_parts).dropped,
        [(2, SubtitleDrop::PartsOnly), (3, SubtitleDrop::PartsOnly)]
    );
}

#[test]
fn a_further_track_has_no_note_and_only_the_flag_of_captions() {
    let no_further = chosen(|answers| answers.further_subtitles = KeepOrLeave::LeaveOut);
    // 160 events of 2,000: neither a full track nor a short one.
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let evidence = facts(vec![(1, times(2000, 10.0, 3.0)), (2, times(160, 11.5, 30.0))]);
    let decision = decide(&title, &evidence, &everything());
    assert_eq!(kept_roles(&decision)[1], (2, SubtitleRole::Further, "count".to_string()));
    assert_eq!(decision.notes, []);
    let decision = decide(&title, &evidence, &no_further);
    assert_eq!(decision.dropped, [(2, SubtitleDrop::Partial)]);
    assert_eq!(decision.notes.iter().map(|noted| noted.note).collect::<Vec<_>>(), [Note::PartialSubtitleDropped]);
    // Closed captions beside a track for the deaf, and a second track that the disc flags as forced.
    let title = dvd(&[
        VIDEO,
        ("vobsub", "eng", 0),
        ("vobsub", "eng", 0),
        ("cc", "eng", 0),
        ("vobsub", "eng", 4096),
        ("vobsub", "eng", 4096),
    ]);
    let short = || times(20, 100.0, 60.0);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events()), (4, short()), (5, short())]);
    let decision = decide(&title, &evidence, &everything());
    let further: Vec<(u32, bool, bool, bool, &str)> = decision
        .kept
        .iter()
        .filter(|track| track.role == SubtitleRole::Further)
        .map(|track| {
            (track.stream, track.forced, track.hearing_impaired, track.closed_captions, track.decided_by.as_str())
        })
        .collect();
    assert_eq!(further, [(3, false, true, true, "closed_captions"), (5, false, false, false, "flag")]);
}

#[test]
fn no_subtitles_means_no_nameless_one_either() {
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS, GERMAN]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    let decision = decide(&title, &evidence, &chosen(|answers| answers.subtitle_languages = SubtitleLanguages::None));
    assert_eq!(decision.kept, []);
    assert_eq!(decision.dropped, [1, 2, 3].map(|stream| (stream, SubtitleDrop::OtherLanguage)));
    assert_eq!((decision.case, decision.confidence), (SubtitleCase::NoEnglish, 0.95));
    assert_eq!(decision.reviews, []);
    let decision = decide(&title, &evidence, &chosen(|answers| answers.subtitle_languages = list(&["deu"])));
    assert_eq!(names(&decision), [(3, "German"), (2, "Unknown language")]);
    assert_eq!(decision.dropped, [(1, SubtitleDrop::OtherLanguage)]);
    assert_eq!((decision.case, decision.confidence), (SubtitleCase::NoEnglish, 0.95));
    // Beside English a track without a language is judged with it and has its name and its place.
    let decision = decide(&title, &evidence, &everything());
    assert_eq!(names(&decision), [(1, "English"), (2, "English (SDH)"), (3, "German")]);
}

#[test]
fn subtitles_follow_the_order_of_the_languages() {
    let title = bluray(&[VIDEO, ENGLISH, GERMAN]);
    let evidence = facts(vec![(1, regular_events())]);
    let german_first = chosen(|answers| {
        answers.subtitle_languages = list(&["eng", "deu"]);
        answers.first_subtitles = FirstSubtitles::Language(code("deu"));
    });
    let mut decision = decide(&title, &evidence, &german_first);
    assert_eq!(names(&decision), [(2, "German"), (1, "English")]);
    // The layout orders them itself.
    decision.kept.reverse();
    let work = wanted_languages(None);
    let audio = decide_audio(&title, &work, &AudioFacts::default(), &german_first);
    let laid_out = layout(&title, &work, &audio, &decision, &german_first);
    assert_eq!(laid_out.tracks.iter().map(|track| track.stream).collect::<Vec<_>>(), [0, 2, 1]);
    // With every language kept the others follow the disc, where a track that is left out counts too.
    let title = bluray(&[VIDEO, ("pgs", "fra", 0), ("pgs", "spa", 0), ("pgs", "fra", 0), GERMAN]);
    let evidence = SubtitleFacts { removed: BTreeSet::from([1]), ..SubtitleFacts::default() };
    let german_first = chosen(|answers| answers.first_subtitles = FirstSubtitles::Language(code("deu")));
    assert_eq!(names(&decide(&title, &evidence, &german_first)), [(4, "German"), (3, "French"), (2, "Spanish")]);
}

#[test]
fn a_doubt_is_asked_only_when_the_kinds_are_treated_differently() {
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let three = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let (a, b) = between_events();
    let both = || facts(vec![(1, regular_events()), (2, sdh_events())]);
    let drops = BTreeMap::from([(1, read_as(Role::Drop)), (2, read_as(Role::Sdh))]);
    // The rows of the table in its order, numbered from 1. In the fourth both tracks were measured and are empty.
    let rows = [
        (&two, facts(vec![(1, a), (2, b)])),
        (&three, facts(vec![(1, regular_events()), (2, sdh_events()), (3, third_events())])),
        (&two, facts(vec![(1, regular_events()), (2, regular_events())])),
        (&two, facts(vec![(1, vec![]), (2, vec![])])),
        (&two, SubtitleFacts { text: Some(&drops), ..both() }),
    ];
    let asked = |answers: &Answers| -> Vec<usize> {
        (1..).zip(&rows)
            .filter(|(_, (title, evidence))| {
                let decision = decide(title, evidence, answers);
                assert_eq!(decision.case == SubtitleCase::Ambiguous, !decision.reviews.is_empty());
                decision.reviews == [ReviewReason::SubtitleAmbiguous]
            })
            .map(|(row, _)| row)
            .collect()
    };
    assert_eq!(asked(&everything()), [0; 0]);
    assert_eq!(asked(&chosen(|answers| answers.special_subtitles = KeepOrLeave::LeaveOut)), [1, 4, 5]);
    assert_eq!(asked(&chosen(|answers| answers.further_subtitles = KeepOrLeave::LeaveOut)), [1, 2, 4]);
    assert_eq!(asked(&chosen(|answers| answers.foreign_parts = KeepOrLeave::LeaveOut)), [4]);
    let one_kind = |kind| chosen(|answers| answers.subtitles_for_deaf = kind);
    assert_eq!(asked(&one_kind(DeafSubtitles::Ordinary)), [1, 2, 3, 4]);
    assert_eq!(asked(&one_kind(DeafSubtitles::ForDeaf)), [1, 2, 3, 4, 5]);
    // Two tracks that nobody measured look empty and would be lost, so they are always asked about, also when only one
    // of them was not measured.
    for evidence in [SubtitleFacts::default(), facts(vec![(1, vec![])])] {
        assert_eq!(decide(&two, &evidence, &everything()).reviews, [ReviewReason::SubtitleAmbiguous]);
    }
    let removed = SubtitleFacts { removed: BTreeSet::from([3]), ..facts(vec![(1, vec![]), (2, vec![])]) };
    assert_eq!(decide(&three, &removed, &everything()).reviews, []);
    // The note of the text stays when nothing is asked. Its "keep" can mean every kind.
    let unsure = BTreeMap::from([(1, read_as(Role::Keep)), (2, read_as(Role::Sdh))]);
    let evidence = SubtitleFacts { text: Some(&unsure), ..both() };
    let decision = decide(&two, &evidence, &everything());
    assert_eq!(decision.reviews, []);
    assert_eq!(
        decision.notes.iter().map(|noted| (noted.note, noted.stream)).collect::<Vec<_>>(),
        [(Note::SubtitleTextDisagrees, Some(1))]
    );
    let no_parts = chosen(|answers| answers.foreign_parts = KeepOrLeave::LeaveOut);
    assert_eq!(decide(&two, &evidence, &no_parts).reviews, [ReviewReason::SubtitleAmbiguous]);
}

#[test]
fn a_doubt_that_changes_nothing_does_not_lower_the_confidence() {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let (a, b) = between_events();
    let decision = decide(&title, &facts(vec![(1, a), (2, b)]), &everything());
    assert_eq!(names(&decision), [(1, "English"), (2, "English")]);
    assert_eq!(decision.reviews, []);
    assert_eq!((decision.case, decision.confidence), (SubtitleCase::Alignment, 0.85));
}
