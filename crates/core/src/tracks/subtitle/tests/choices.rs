//! Tests of the subtitle rule over the user's answers (the what-to-keep design, parts 5.2 and 9.2 to 9.4).

use super::roles::{
    between_events, bluray, described_second, dvd, facts, kept_roles, regular_events, sdh_events, times,
};
use super::*;
use crate::keep::{DeafSubtitles, FirstSubtitles, KeepOrLeave, Language, SoundLanguages, SubtitleLanguages};
use crate::lang::{language_name, wanted_languages};
use crate::remembered::{signature, SubtitleOverride, SubtitleOverrideEntry};
use crate::review::{Note, ReviewReason};
use crate::subtitle::text::{Decision, Role, COMMENTARY_NOTE};
use crate::tracks::audio::{decide_audio, AudioFacts};
use crate::tracks::layout::{layout, OutputTrack};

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

/// The text rule's decision for one stream, without a review. Its "drop" is the one of a commentary.
fn read_as(role: Role) -> Decision {
    Decision { role, review: None, note: (role == Role::Drop).then(|| COMMENTARY_NOTE.to_string()) }
}

/// The same with a review of its own: the text is not sure.
fn unsure_of(role: Role) -> Decision {
    Decision { review: Some("subtitle_ambiguous".to_string()), ..read_as(role) }
}

/// The text rule's "drop" for another reason than a commentary.
fn dropped_as(note: &str) -> Decision {
    Decision { role: Role::Drop, review: None, note: Some(note.to_string()) }
}

/// The two other notes of the text rule's "drop".
const NOT_ENGLISH: &str = "not English (tag und)";
const PARTIAL: &str = "partial_subtitle_dropped";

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

/// The decisions when the user gave this answer for one stream: in this job's review, then for an earlier rip.
fn answered(
    title: &Title,
    evidence: &SubtitleFacts<'_>,
    answers: &Answers,
    stream: u32,
    action: SubtitleOverride,
) -> [SubtitleDecision; 2] {
    all_answered(title, evidence, answers, &[stream], action)
}

/// The same with this answer for each of these streams.
fn all_answered(
    title: &Title,
    evidence: &SubtitleFacts<'_>,
    answers: &Answers,
    streams: &[u32],
    action: SubtitleOverride,
) -> [SubtitleDecision; 2] {
    let entry = |&stream: &u32| {
        let signature = signature(&title.streams, stream as usize);
        SubtitleOverrideEntry { signature, action: action.clone(), by: None }
    };
    let earlier: Vec<SubtitleOverrideEntry> = streams.iter().map(entry).collect();
    let review = streams.iter().map(|&stream| (stream, action.clone())).collect();
    let reviewed = SubtitleFacts { reviewed: Some(&review), ..evidence.clone() };
    let remembered = SubtitleFacts { remembered: Some(&earlier), ..evidence.clone() };
    [decide(title, &reviewed, answers), decide(title, &remembered, answers)]
}

/// `decided_by` of a track that `answered`'s decisions keep on the user's word.
const BY_THE_USER: [&str; 2] = ["reviewed", "remembered"];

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
    // Its other reasons to drop a track name no commentary.
    for note in [NOT_ENGLISH, PARTIAL] {
        let text = BTreeMap::from([(3, dropped_as(note))]);
        let other = SubtitleFacts { text: Some(&text), ..evidence.clone() };
        assert_eq!(names(&decide(&three, &other, &everything()))[2], (3, "English (Other)"), "{note}");
    }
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
fn a_nameless_track_counts_as_an_english_one() {
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    let kept = |kind| {
        let decision = decide(&title, &evidence, &chosen(|answers| answers.subtitles_for_deaf = kind));
        (streams(&decision), decision.dropped)
    };
    assert_eq!(kept(DeafSubtitles::Ordinary), (vec![1], vec![(2, SubtitleDrop::NotThatKind)]));
    assert_eq!(kept(DeafSubtitles::ForDeaf), (vec![2], vec![(1, SubtitleDrop::NotThatKind)]));
}

#[test]
fn an_empty_track_takes_no_other_one_s_place() {
    let title = dvd(&[VIDEO, ("vobsub", "eng", 0), ("cc", "eng", 0)]);
    let ordinary = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    let for_deaf = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::ForDeaf);
    // Closed captions with nothing in them, and then ordinary subtitles with nothing in them.
    let no_captions = facts(vec![(1, regular_events()), (2, vec![])]);
    let only_captions = facts(vec![(1, vec![]), (2, times(900, 10.0, 6.0))]);
    let kept = |evidence: &SubtitleFacts<'_>, answers: &Answers| streams(&decide(&title, evidence, answers));
    assert_eq!([kept(&no_captions, &for_deaf), kept(&only_captions, &ordinary)], [[1, 2], [1, 2]]);
    // The empty track itself goes when its kind is left out.
    assert_eq!([kept(&no_captions, &ordinary), kept(&only_captions, &for_deaf)], [[1], [2]]);
    // Captions that MakeMKV removed as empty.
    let removed = SubtitleFacts { removed: BTreeSet::from([2]), ..facts(vec![(1, regular_events())]) };
    assert!(kept(&removed, &for_deaf).contains(&1));
    // A track that nobody measured is not known to be empty.
    assert_eq!(kept(&SubtitleFacts::default(), &for_deaf), [2]);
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
fn several_closed_captions_of_a_language_are_all_for_the_deaf() {
    let ordinary = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    let nothing = SubtitleFacts::default();
    let alone = dvd(&[VIDEO, ("cc", "deu", 0), ("cc", "deu", 0)]);
    for answers in [&everything(), &ordinary] {
        assert_eq!(names(&decide(&alone, &nothing, answers)), [(1, "German (SDH)"), (2, "German (SDH)")]);
    }
    let beside = dvd(&[VIDEO, ("cc", "deu", 0), ("cc", "deu", 0), ("vobsub", "deu", 0)]);
    assert_eq!(streams(&decide(&beside, &nothing, &everything())), [3, 1, 2]);
    let decision = decide(&beside, &nothing, &ordinary);
    assert_eq!(streams(&decision), [3]);
    assert_eq!(decision.dropped, [(1, SubtitleDrop::NotThatKind), (2, SubtitleDrop::NotThatKind)]);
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

/// KP3-R13: the kept tracks that subtitle_ambiguous is about, for the review sheet. One title for each row of the table
/// of doubts, and the pair in between a second time without the missing pick.
#[test]
fn the_tracks_in_doubt_are_the_kept_ones() {
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let three = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let flagged = bluray(&[VIDEO, ("pgs", "eng", 4096), ENGLISH]);
    let (a, b) = between_events();
    let both = || facts(vec![(1, regular_events()), (2, sdh_events())]);
    let drops = BTreeMap::from([(1, read_as(Role::Drop)), (2, read_as(Role::Sdh))]);
    let no_special = || chosen(|answers| answers.special_subtitles = KeepOrLeave::LeaveOut);
    let no_further = || chosen(|answers| answers.further_subtitles = KeepOrLeave::LeaveOut);
    let ordinary = || chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    let in_doubt = |title: &Title, evidence: &SubtitleFacts<'_>, answers: &Answers| -> Vec<u32> {
        let decision = decide(title, evidence, answers);
        assert_eq!(decision.reviews, [ReviewReason::SubtitleAmbiguous]);
        assert!(decision.in_doubt.iter().all(|stream| streams(&decision).contains(stream)), "{decision:?}");
        decision.in_doubt
    };
    // The pair, without a pick and with one: the dialogue of the third title is not in doubt with its own kind, but
    // each of its tracks is with the one between.
    let pair = facts(vec![(1, a), (2, b.clone())]);
    assert_eq!(in_doubt(&two, &pair, &no_special()), [1, 2]);
    let between = facts(vec![(1, regular_events()), (2, sdh_events()), (3, b)]);
    assert_eq!(in_doubt(&three, &between, &no_special()), [1, 2, 3]);
    // The group of three: the third track is left out, or the one for the deaf is.
    let group = facts(vec![(1, regular_events()), (2, sdh_events()), (3, third_events())]);
    assert_eq!(in_doubt(&three, &group, &no_further()), [1, 2]);
    assert_eq!(in_doubt(&three, &group, &ordinary()), [1, 3]);
    // Two with equally many lines, one of which is left out.
    let equal = facts(vec![(1, regular_events()), (2, regular_events())]);
    assert_eq!(in_doubt(&two, &equal, &ordinary()), [1]);
    // No full track: of those left to judge the one with lines stays, or none does.
    let short = facts(vec![(1, times(20, 100.0, 60.0)), (2, vec![])]);
    assert_eq!(in_doubt(&flagged, &short, &no_special()), [1]);
    assert_eq!(in_doubt(&two, &facts(vec![(1, vec![]), (2, vec![])]), &no_special()), [0; 0]);
    // Only the track whose text disagrees, not the one beside it.
    let read = SubtitleFacts { text: Some(&drops), ..both() };
    assert_eq!(in_doubt(&two, &read, &no_special()), [1]);

    // Nothing asked: no track and no key. The rules from before the choices ask of no track.
    for (evidence, answers) in [(&pair, everything()), (&both(), no_special()), (&pair, today()), (&read, today())] {
        let decision = decide(&two, evidence, &answers);
        assert_eq!(decision.reviews.is_empty(), !answers.before_choices);
        assert_eq!(decision.in_doubt, [0; 0]);
        assert_eq!(serde_json::to_value(&decision).unwrap().get("in_doubt"), None);
    }
    let saved = serde_json::to_value(decide(&two, &pair, &no_special())).unwrap();
    assert_eq!(saved["in_doubt"], json!([1, 2]));
}

/// A track with a word of the user is not asked about, and neither is any track once each has one.
#[test]
fn a_track_that_the_user_settled_is_not_in_doubt() {
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let (a, b) = between_events();
    let pair = facts(vec![(1, a), (2, b)]);
    let no_special = chosen(|answers| answers.special_subtitles = KeepOrLeave::LeaveOut);
    let keep = SubtitleOverride::Keep { role: SubtitleRole::Regular };
    for decision in answered(&two, &pair, &no_special, 1, keep.clone()) {
        assert_eq!((streams(&decision), &decision.in_doubt), (vec![1, 2], &vec![2]));
        assert_eq!(decision.reviews, [ReviewReason::SubtitleAmbiguous]);
    }
    for decision in all_answered(&two, &pair, &no_special, &[1, 2], keep) {
        assert_eq!((streams(&decision), decision.in_doubt), (vec![1, 2], vec![]));
        assert_eq!(decision.reviews, []);
    }
}

/// KP4-R7: what the pass of the subtitles did not find is not asked about where the user has settled the tracks.
#[test]
fn the_user_s_words_settle_the_tracks_that_the_pass_would_judge() {
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS, GERMAN, ENGLISH]);
    let answers = everything();
    let open = |words: &[u32], facts: SubtitleFacts<'_>| {
        let keep = SubtitleOverride::Keep { role: SubtitleRole::Regular };
        let reviewed: BTreeMap<u32, SubtitleOverride> = words.iter().map(|stream| (*stream, keep.clone())).collect();
        unsettled(&title, &SubtitleFacts { reviewed: Some(&reviewed), ..facts }, &answers)
    };
    assert_eq!(open(&[], SubtitleFacts::default()), [1, 2, 4]);
    assert_eq!(open(&[1, 2], SubtitleFacts::default()), [4]);
    assert_eq!(open(&[1, 2, 4], SubtitleFacts::default()), [0; 0]);
    let without = SubtitleFacts { removed: BTreeSet::from([4]), ..SubtitleFacts::default() };
    assert_eq!(open(&[1, 2], without), [0; 0]);
    // An earlier rip's file settles them as long as this job's review says nothing (KP3-E23).
    let by_file = SubtitleFacts { settled: true, ..SubtitleFacts::default() };
    assert_eq!(open(&[], by_file.clone()), [0; 0]);
    assert_eq!(open(&[1], by_file), [2, 4]);
}

/// The user decided on both tracks of a pair in between. The third track of their group is in no doubt.
#[test]
fn a_settled_pair_is_not_asked_about_for_the_rest_of_its_group() {
    let three = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let whole = times(1000, 10.0, 6.0);
    let pair = facts(vec![(1, whole[..650].to_vec()), (2, whole[350..].to_vec()), (3, whole)]);
    let no_special = chosen(|answers| answers.special_subtitles = KeepOrLeave::LeaveOut);
    let open = decide(&three, &pair, &no_special);
    assert_eq!((open.groups, open.in_doubt), (vec![vec![1, 2, 3]], vec![1, 2]));
    assert_eq!(open.reviews, [ReviewReason::SubtitleAmbiguous]);
    for decision in all_answered(&three, &pair, &no_special, &[1, 2], SubtitleOverride::Drop) {
        assert_eq!((streams(&decision), decision.reviews), (vec![3], vec![]));
    }
}

/// A track that nobody measured looks empty, and English subtitles could be lost with it. Only a word on that track
/// settles the doubt.
#[test]
fn an_unmeasured_track_is_settled_by_its_own_word_alone() {
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let keep = SubtitleOverride::Keep { role: SubtitleRole::Regular };
    let no_special = chosen(|answers| answers.special_subtitles = KeepOrLeave::LeaveOut);
    let unmeasured = facts(vec![(1, vec![])]);
    for decision in answered(&two, &unmeasured, &no_special, 1, keep.clone()) {
        assert_eq!((streams(&decision), decision.reviews), (vec![1], vec![ReviewReason::SubtitleAmbiguous]));
    }
    for decision in answered(&two, &unmeasured, &no_special, 2, keep.clone()) {
        assert_eq!((streams(&decision), decision.reviews), (vec![2], vec![]));
    }
    // One that was measured and is empty needs no word.
    for decision in answered(&two, &facts(vec![(1, vec![]), (2, vec![])]), &no_special, 1, keep) {
        assert_eq!((streams(&decision), decision.reviews), (vec![1], vec![]));
    }
}

/// The answers that leave out one thing, each with a word for it, after the ones that keep everything.
fn leaving_out() -> [(&'static str, Answers); 6] {
    [
        ("nothing", everything()),
        ("special", chosen(|answers| answers.special_subtitles = KeepOrLeave::LeaveOut)),
        ("further", chosen(|answers| answers.further_subtitles = KeepOrLeave::LeaveOut)),
        ("parts", chosen(|answers| answers.foreign_parts = KeepOrLeave::LeaveOut)),
        ("for the deaf", chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary)),
        ("ordinary", chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::ForDeaf)),
    ]
}

/// What the answers must leave out for this title to be asked about.
fn asked_without(title: &Title, evidence: &SubtitleFacts<'_>) -> Vec<&'static str> {
    let asks = |answers: &Answers| decide(title, evidence, answers).reviews == [ReviewReason::SubtitleAmbiguous];
    leaving_out().iter().filter(|(_, answers)| asks(answers)).map(|(word, _)| *word).collect()
}

#[test]
fn a_pair_in_between_and_a_missing_pick_are_each_a_doubt() {
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let three = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let between = facts(vec![(1, regular_events()), (2, sdh_events()), (3, between_events().1)]);
    let no_pick = facts(vec![(1, regular_events()), (2, other_events())]);
    // Each has its own cause and not the other one's.
    let causes = |title: &Title, evidence: &SubtitleFacts<'_>| {
        let decision = decide(title, evidence, &everything());
        (decision.pairs.iter().any(|pair| pair.3 == Band::Between), decision.dialogue_pick.is_none())
    };
    assert_eq!([causes(&three, &between), causes(&two, &no_pick)], [(true, false), (false, true)]);
    let expected = vec!["special", "further", "for the deaf", "ordinary"];
    assert_eq!([asked_without(&three, &between), asked_without(&two, &no_pick)], [expected.clone(), expected]);
}

#[test]
fn a_track_that_the_text_calls_not_english_is_asked_about_when_it_stays() {
    let foreign = BTreeMap::from([(2, dropped_as(NOT_ENGLISH))]);
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    let read = SubtitleFacts { text: Some(&foreign), ..evidence.clone() };
    // It is the one for the deaf by its timing, and goes when that kind is left out.
    assert_eq!(asked_without(&title, &read), ["nothing", "special", "further", "parts", "ordinary"]);
    // The only dialogue stays whichever kind is wanted.
    let only = bluray(&[VIDEO, ("pgs", "eng", 4096), NAMELESS]);
    let short = facts(vec![(1, times(20, 100.0, 60.0)), (2, regular_events())]);
    let read = SubtitleFacts { text: Some(&foreign), ..short };
    assert_eq!(names(&decide(&only, &read, &everything())), [(1, "English (Forced)"), (2, "English")]);
    assert_eq!(asked_without(&only, &read), ["nothing", "special", "further", "parts", "for the deaf", "ordinary"]);
    // One that the text calls partial would be a further track.
    let partial = BTreeMap::from([(2, dropped_as(PARTIAL))]);
    let read = SubtitleFacts { text: Some(&partial), ..evidence };
    assert_eq!(asked_without(&title, &read), ["further", "for the deaf"]);
}

#[test]
fn a_text_that_is_unsure_leaves_its_kinds_open() {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    // Two full tracks of one dialogue, each with the role that its timing gives it.
    let text = BTreeMap::from([(1, unsure_of(Role::Regular)), (2, unsure_of(Role::Sdh))]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    let read = SubtitleFacts { text: Some(&text), ..evidence };
    assert_eq!(asked_without(&title, &read), ["for the deaf", "ordinary"]);
    // A track for the parts in another language can be anything.
    let text = BTreeMap::from([(2, unsure_of(Role::Forced))]);
    let evidence = facts(vec![(1, regular_events()), (2, times(20, 100.0, 60.0))]);
    let read = SubtitleFacts { text: Some(&text), ..evidence };
    assert_eq!(asked_without(&title, &read), ["special", "further", "parts", "for the deaf", "ordinary"]);
}

#[test]
fn the_only_dialogue_is_not_asked_about_for_its_kind() {
    let only = bluray(&[VIDEO, ("pgs", "eng", 4096), NAMELESS]);
    let short = facts(vec![(1, times(20, 100.0, 60.0)), (2, regular_events())]);
    // It stays whichever kind is wanted, so it does not matter which of the two the text calls it.
    for verdict in [read_as(Role::Sdh), unsure_of(Role::Regular)] {
        let text = BTreeMap::from([(2, verdict)]);
        let read = SubtitleFacts { text: Some(&text), ..short.clone() };
        assert_eq!(asked_without(&only, &read), Vec::<&str>::new(), "{text:?}");
        for answers in [everything(), today()] {
            let notes = decide(&only, &read, &answers).notes;
            let said = notes.iter().filter(|noted| noted.note == Note::SubtitleTextDisagrees);
            assert_eq!(said.map(|noted| noted.stream).collect::<Vec<_>>(), [Some(2)], "{text:?}");
        }
        assert_eq!(decide(&only, &read, &today()).reviews, [ReviewReason::SubtitleAmbiguous], "{text:?}");
    }
    // Of a pair, one kind goes with the other answer, so the doubt is asked about.
    let pair = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let text = BTreeMap::from([(2, read_as(Role::Regular))]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    let read = SubtitleFacts { text: Some(&text), ..evidence };
    assert_eq!(asked_without(&pair, &read), ["for the deaf", "ordinary"]);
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

#[test]
fn the_user_s_word_commentary_is_kept_as_a_word() {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH, GERMAN]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    let said = |answers: &Answers, stream| answered(&title, &evidence, answers, stream, SubtitleOverride::Commentary);
    // Every kind and language kept: a commentary, in English as in German.
    for (decision, by) in said(&everything(), 2).iter().zip(BY_THE_USER) {
        assert_eq!(names(decision), [(1, "English"), (3, "German"), (2, "English (Commentary)")]);
        let track = &decision.kept[2];
        assert_eq!((track.role, track.commentary, track.decided_by.as_str()), (SubtitleRole::Special, true, by));
    }
    for (decision, by) in said(&everything(), 3).iter().zip(BY_THE_USER) {
        assert_eq!(names(decision), [(1, "English"), (2, "English (SDH)"), (3, "German (Commentary)")]);
        assert_eq!(decision.kept[2].decided_by, by);
    }
    // Special subtitles left out.
    let no_special = chosen(|answers| answers.special_subtitles = KeepOrLeave::LeaveOut);
    for stream in [2, 3] {
        for decision in said(&no_special, stream) {
            assert_eq!(decision.dropped, [(stream, SubtitleDrop::SaidCommentary)]);
            assert_eq!(decision.kept.len(), 2);
        }
    }
    // The word says only what the track is, so its language still counts.
    let english = chosen(|answers| answers.subtitle_languages = list(&["eng"]));
    let none = chosen(|answers| answers.subtitle_languages = SubtitleLanguages::None);
    for answers in [&english, &none] {
        for decision in said(answers, 3) {
            assert_eq!(decision.dropped.last(), Some(&(3, SubtitleDrop::OtherLanguage)));
        }
    }
    let nameless = bluray(&[VIDEO, GERMAN, NAMELESS]);
    let said_nameless =
        |answers: &Answers| answered(&nameless, &SubtitleFacts::default(), answers, 2, SubtitleOverride::Commentary);
    for decision in said_nameless(&chosen(|answers| answers.subtitle_languages = list(&["deu"]))) {
        assert_eq!(names(&decision), [(1, "German"), (2, "Unknown language (Commentary)")]);
    }
    for decision in said_nameless(&none) {
        assert_eq!(decision.dropped, [(1, SubtitleDrop::OtherLanguage), (2, SubtitleDrop::OtherLanguage)]);
    }
}

#[test]
fn the_rules_from_before_the_choices_drop_a_track_called_a_commentary() {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH, GERMAN]);
    // Two tracks in doubt; and a partial track, whose note goes with the answer.
    let (a, b) = between_events();
    let doubtful = facts(vec![(1, a), (2, b)]);
    let partial = facts(vec![(1, times(2000, 10.0, 3.0)), (2, times(160, 11.5, 30.0))]);
    for evidence in [doubtful, partial] {
        let said = |action| answered(&title, &evidence, &today(), 2, action);
        let dropped = said(SubtitleOverride::Drop);
        assert_eq!(said(SubtitleOverride::Commentary), dropped);
        for (decision, why) in dropped.iter().zip([SubtitleDrop::Reviewed, SubtitleDrop::Remembered]) {
            assert_eq!(decision.dropped, [(2, why), (3, SubtitleDrop::OtherLanguage)]);
        }
        // In another language the word is ignored, as every answer is.
        let without = decide(&title, &evidence, &today());
        for action in [SubtitleOverride::Drop, SubtitleOverride::Commentary] {
            assert_eq!(answered(&title, &evidence, &today(), 3, action), [without.clone(), without.clone()]);
        }
        // With an answer for each track that counts nothing is left to ask.
        let every = |action| all_answered(&title, &evidence, &today(), &[1, 2], action);
        let dropped = every(SubtitleOverride::Drop);
        assert_eq!(every(SubtitleOverride::Commentary), dropped);
        for decision in &dropped {
            assert_eq!((decision.confidence, decision.reviews.as_slice()), (1.0, &[][..]));
        }
    }
}

#[test]
fn an_answer_counts_in_every_language() {
    let keep = SubtitleOverride::Keep { role: SubtitleRole::Regular };
    let nothing = SubtitleFacts::default();
    let title = bluray(&[VIDEO, ENGLISH, GERMAN]);
    let english = chosen(|answers| answers.subtitle_languages = list(&["eng"]));
    for (decision, by) in answered(&title, &nothing, &english, 2, keep.clone()).iter().zip(BY_THE_USER) {
        assert_eq!(names(decision), [(1, "English"), (2, "German")]);
        assert_eq!(decision.kept[1].decided_by, by);
        assert_eq!(decision.dropped, []);
    }
    for decision in answered(&title, &nothing, &today(), 2, keep.clone()) {
        assert_eq!(names(&decision), [(1, "English")]);
        assert_eq!(decision.dropped, [(2, SubtitleDrop::OtherLanguage)]);
    }
    // A language that is not chosen stands behind the chosen ones, and a track without a language last.
    let title = bluray(&[VIDEO, NAMELESS, GERMAN, ("pgs", "fra", 0)]);
    let french = chosen(|answers| answers.subtitle_languages = list(&["fra"]));
    for decision in answered(&title, &nothing, &french, 2, keep.clone()) {
        assert_eq!(names(&decision), [(3, "French"), (2, "German"), (1, "Unknown language")]);
    }
    // "Drop" acts on every track too.
    let whys = [SubtitleDrop::Reviewed, SubtitleDrop::Remembered];
    for (decision, why) in answered(&title, &nothing, &french, 3, SubtitleOverride::Drop).iter().zip(whys) {
        assert_eq!(names(decision), [(1, "Unknown language")]);
        assert_eq!(decision.dropped, [(2, SubtitleDrop::OtherLanguage), (3, why)]);
    }
}

/// The three words that take a track out of the dialogue, each with why the track is dropped, if it is: by this job's
/// review, then by an earlier rip.
fn words_that_take_away() -> [(SubtitleOverride, [Option<SubtitleDrop>; 2]); 3] {
    [
        (SubtitleOverride::Drop, [Some(SubtitleDrop::Reviewed), Some(SubtitleDrop::Remembered)]),
        (SubtitleOverride::Commentary, [None, None]),
        (SubtitleOverride::Keep { role: SubtitleRole::Forced }, [None, None]),
    ]
}

#[test]
fn the_other_kind_comes_back_when_the_user_takes_the_dialogue_away() {
    use SubtitleRole::{Regular, Sdh};
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    for (kind, taken, other, role) in [(DeafSubtitles::Ordinary, 1, 2, Sdh), (DeafSubtitles::ForDeaf, 2, 1, Regular)] {
        let answers = chosen(|answers| answers.subtitles_for_deaf = kind);
        for (word, whys) in words_that_take_away() {
            for (decision, why) in answered(&title, &evidence, &answers, taken, word.clone()).iter().zip(whys) {
                let back = decision.kept.iter().find(|track| track.stream == other);
                assert_eq!(back.map(|track| track.role), Some(role), "{word:?} for {taken}");
                assert_eq!(decision.dropped, why.map(|why| (taken, why)).into_iter().collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn the_other_kind_comes_back_in_a_language_that_goes_by_marks() {
    let title = bluray(&[VIDEO, GERMAN, GERMAN]);
    let record = record_of(&title, &[(2, "German SDH")]);
    let evidence = SubtitleFacts { discdb: Some(&record), ..SubtitleFacts::default() };
    let ordinary = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    assert_eq!(decide(&title, &evidence, &ordinary).dropped, [(2, SubtitleDrop::NotThatKind)]);
    for (word, _) in words_that_take_away() {
        for decision in answered(&title, &evidence, &ordinary, 1, word.clone()) {
            assert!(names(&decision).contains(&(2, "German (SDH)")), "{word:?}: {:?}", decision.dropped);
        }
    }
}

#[test]
fn a_track_that_the_user_keeps_in_its_own_role_still_takes_the_other_kind_s_place() {
    use SubtitleRole::{Regular, Sdh};
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let evidence = facts(vec![(1, regular_events()), (2, sdh_events())]);
    for (kind, stays, goes, role) in [(DeafSubtitles::Ordinary, 1, 2, Regular), (DeafSubtitles::ForDeaf, 2, 1, Sdh)] {
        let answers = chosen(|answers| answers.subtitles_for_deaf = kind);
        for decision in answered(&title, &evidence, &answers, stays, SubtitleOverride::Keep { role }) {
            assert_eq!(streams(&decision), [stays]);
            assert_eq!(decision.dropped, [(goes, SubtitleDrop::NotThatKind)]);
        }
    }
}

#[test]
fn a_track_that_comes_back_is_asked_about_when_the_text_calls_it_not_english() {
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS]);
    let foreign = BTreeMap::from([(2, dropped_as(NOT_ENGLISH))]);
    let evidence = SubtitleFacts { text: Some(&foreign), ..facts(vec![(1, regular_events()), (2, sdh_events())]) };
    let ordinary = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    // It goes, whatever it is.
    assert_eq!(decide(&title, &evidence, &ordinary).reviews, []);
    for decision in answered(&title, &evidence, &ordinary, 1, SubtitleOverride::Drop) {
        assert_eq!(decision.reviews, [ReviewReason::SubtitleAmbiguous]);
        assert_eq!(names(&decision), [(2, "English (SDH)")]);
    }
}

/// Facts with what the file says of each track's events, for the streams from 1 on, and nothing measured.
fn counted<'a>(counts: &[Option<usize>]) -> SubtitleFacts<'a> {
    SubtitleFacts { counts: (1..).zip(counts.iter().copied()).collect(), ..SubtitleFacts::default() }
}

/// The 24 combinations of the answers about the kinds of subtitles, every language kept.
fn every_mix() -> Vec<Answers> {
    let mut out = Vec::new();
    for deaf in [DeafSubtitles::Both, DeafSubtitles::Ordinary, DeafSubtitles::ForDeaf] {
        for case in 0..8 {
            let [parts, special, further] =
                [1, 2, 4].map(|bit| if case & bit != 0 { KeepOrLeave::LeaveOut } else { KeepOrLeave::Keep });
            out.push(chosen(|answers| {
                answers.subtitles_for_deaf = deaf;
                answers.foreign_parts = parts;
                answers.special_subtitles = special;
                answers.further_subtitles = further;
            }));
        }
    }
    out
}

/// The role of each kept track and how it was decided, by stream.
fn roles_of(decision: &SubtitleDecision) -> Vec<(u32, SubtitleRole, String)> {
    let mut out = kept_roles(decision);
    out.sort_by_key(|(stream, ..)| *stream);
    out
}

/// One line of `roles_of`.
fn role(stream: u32, role: SubtitleRole, by: &str) -> (u32, SubtitleRole, String) {
    (stream, role, by.to_string())
}

#[test]
fn counts_say_what_is_full_and_short_where_nothing_was_measured() {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let decision = decide(&title, &counted(&[Some(1000), Some(1300), Some(40)]), &everything());
    assert_eq!(names(&decision), [(3, "English (Forced)"), (1, "English"), (2, "English (SDH)")]);
    assert_eq!(decision.reviews, []);
    let by_count = |track: &SubtitleTrack| (track.events, track.decided_by == "count");
    let expected = [Some(40), Some(1000), Some(1300)].map(|events| (events, true));
    assert_eq!(decision.kept.iter().map(by_count).collect::<Vec<_>>(), expected);
    assert_eq!((decision.full, decision.pairs), (vec![1, 2], vec![]));
    // One that is neither full nor short, and one that MakeMKV made from another, with lines and without.
    let no_further = chosen(|answers| answers.further_subtitles = KeepOrLeave::LeaveOut);
    let title = bluray(&[VIDEO, ENGLISH, ("pgs", "eng", 6144), ENGLISH]);
    let decision = decide(&title, &counted(&[Some(2000), Some(20), Some(160)]), &no_further);
    assert_eq!(names(&decision), [(2, "English (Forced)"), (1, "English")]);
    assert_eq!(decision.dropped, [(3, SubtitleDrop::Partial)]);
    let decision = decide(&title, &counted(&[Some(2000), Some(0), Some(160)]), &no_further);
    assert_eq!(decision.dropped, [(2, SubtitleDrop::DerivedForcedOnlyEmpty), (3, SubtitleDrop::Partial)]);
    // The only track there is, with a count and without one. Beside a short one its count chose it.
    let one = bluray(&[VIDEO, ENGLISH]);
    for count in [Some(1000), None] {
        let decision = decide(&one, &counted(&[count]), &everything());
        assert_eq!(roles_of(&decision), [role(1, SubtitleRole::Regular, "single")]);
        assert_eq!((decision.case, decision.reviews), (SubtitleCase::OneFull, vec![]));
    }
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let decision = decide(&two, &counted(&[Some(1000), Some(40)]), &everything());
    assert_eq!(roles_of(&decision)[0], role(1, SubtitleRole::Regular, "count"));
}

/// The roles where every kind is kept and the full tracks were not timed: one group, no pair, no question.
fn untimed_roles(title: &Title, evidence: &SubtitleFacts<'_>) -> Vec<(u32, SubtitleRole, String)> {
    let decision = decide(title, evidence, &everything());
    assert!(decision.pairs.is_empty() && decision.reviews.is_empty(), "{decision:?}");
    assert_eq!(decision.groups.len(), 1);
    roles_of(&decision)
}

#[test]
fn full_tracks_without_times_are_one_dialogue() {
    use SubtitleRole::{Further, Regular, Sdh};
    let three = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let roles = untimed_roles;
    assert_eq!(
        roles(&three, &counted(&[Some(1000), Some(1100), Some(1300)])),
        [role(1, Regular, "count"), role(2, Further, "count"), role(3, Sdh, "count")]
    );
    // A track without a count is taken as full, and nothing says which of the two it is.
    let unknown = |stream| role(stream, Further, "no_mark");
    assert_eq!(roles(&two, &counted(&[Some(1000), None])), [role(1, Regular, "count"), unknown(2)]);
    assert_eq!(roles(&two, &counted(&[None, Some(1000)])), [unknown(1), role(2, Regular, "count")]);
    assert_eq!(roles(&two, &counted(&[None, None])), [role(1, Regular, "no_mark"), unknown(2)]);
    assert_eq!(
        roles(&three, &counted(&[None, Some(1300), Some(1000)])),
        [unknown(1), role(2, Sdh, "count"), role(3, Regular, "count")]
    );
    // TheDiscDB's word goes before the counts.
    let record = record_of(&two, &[(2, "English SDH")]);
    let described = SubtitleFacts { discdb: Some(&record), ..counted(&[Some(1000), None]) };
    assert_eq!(roles(&two, &described), [role(1, Regular, "description"), role(2, Sdh, "description")]);
    // One of them was measured: there is still no pair to compare.
    let half = SubtitleFacts { counts: BTreeMap::from([(2, Some(1300))]), ..facts(vec![(1, regular_events())]) };
    assert_eq!(roles(&two, &half), [role(1, Regular, "count"), role(2, Sdh, "count")]);
    // Nothing shows that they are one dialogue, so lazymkv asks where the answers do not keep every kind of it.
    let expected = ["special", "further", "for the deaf", "ordinary"];
    for counts in [[Some(1000), Some(1300)], [Some(1000), None]] {
        assert_eq!(asked_without(&two, &counted(&counts)), expected, "{counts:?}");
    }
    // One without a count that is left out could be the dialogue, so the word on the other one does not settle it.
    let no_further = chosen(|answers| answers.further_subtitles = KeepOrLeave::LeaveOut);
    let evidence = counted(&[Some(1000), None]);
    assert_eq!(decide(&two, &evidence, &no_further).dropped, [(2, SubtitleDrop::ExtraDialogueTrack)]);
    for decision in answered(&two, &evidence, &no_further, 1, SubtitleOverride::Drop) {
        assert_eq!((decision.kept, decision.reviews), (vec![], vec![ReviewReason::SubtitleAmbiguous]));
    }
    for decision in all_answered(&two, &evidence, &no_further, &[1, 2], SubtitleOverride::Drop) {
        assert_eq!(decision.reviews, []);
    }
}

#[test]
fn the_described_dialogue_is_the_ordinary_one_where_nothing_was_timed() {
    use SubtitleRole::{Further, Regular, Sdh};
    // KP4-E14: TheDiscDB's word goes before every count. Another track is for the deaf only if it has more lines.
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let record = record_of(&title, &[(1, "English")]);
    for (counts, second) in [
        ([Some(1300), Some(1000)], Further),
        ([Some(1000), Some(1000)], Further),
        ([None, Some(1000)], Further),
        ([Some(1000), Some(1300)], Sdh),
    ] {
        let described = SubtitleFacts { discdb: Some(&record), ..counted(&counts) };
        let expected = [role(1, Regular, "description"), role(2, second, "count")];
        assert_eq!(untimed_roles(&title, &described), expected, "{counts:?}");
    }
}

#[test]
fn a_track_without_a_language_takes_no_place_by_its_count() {
    use SubtitleRole::{Further, Regular};
    // KP4-E14: it can be in another language, so its count says nothing beside the English one's.
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS]);
    for count in [1000, 1700] {
        let evidence = counted(&[Some(1300), Some(count)]);
        let expected = [role(1, Regular, "count"), role(2, Further, "no_mark")];
        assert_eq!(untimed_roles(&title, &evidence), expected, "{count}");
    }
    // KP4-E15: nor does it take the place of a short English one, or of one without a count that comes after it.
    let short = decide(&title, &counted(&[Some(140), Some(1000)]), &everything());
    assert_eq!(names(&short), [(1, "English"), (2, "English (Other)")]);
    assert_eq!(roles_of(&short), [role(1, Regular, "count"), role(2, Further, "no_mark")]);
    assert!(short.kept.iter().all(|track| !track.forced && !track.hearing_impaired));
    let title = bluray(&[VIDEO, NAMELESS, ENGLISH]);
    let expected = [role(1, Further, "no_mark"), role(2, Regular, "no_mark")];
    assert_eq!(untimed_roles(&title, &counted(&[Some(1000), None])), expected);
    // Among tracks without a language the first one is the ordinary one.
    let title = bluray(&[VIDEO, NAMELESS, NAMELESS]);
    let expected = [role(1, Regular, "no_mark"), role(2, Further, "no_mark")];
    assert_eq!(untimed_roles(&title, &counted(&[Some(1300), Some(1000)])), expected);
}

#[test]
fn a_track_without_a_language_stands_behind_the_one_for_the_deaf() {
    use SubtitleRole::{Further, Regular, Sdh};
    // KP4-E15's reason: nobody read it, so the track that says it is English shows by itself, also one that TheDiscDB
    // calls the one for the deaf.
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS, NAMELESS]);
    let for_deaf = record_of(&title, &[(1, "English SDH")]);
    for counts in [[Some(1300), Some(1000), Some(1000)], [None, Some(1000), None], [Some(1000), None, Some(1300)]] {
        let described = SubtitleFacts { discdb: Some(&for_deaf), ..counted(&counts) };
        let expected = [role(1, Sdh, "description"), role(2, Further, "no_mark"), role(3, Further, "no_mark")];
        assert_eq!(untimed_roles(&title, &described), expected, "{counts:?}");
        let decision = decide(&title, &described, &everything());
        assert_eq!(names(&decision), [(1, "English (SDH)"), (2, "English (Other)"), (3, "English (Other)")]);
    }
    // TheDiscDB's word on a track goes first, and an English one that it does not describe is the ordinary one.
    let dialogue = record_of(&title, &[(1, "English SDH"), (3, "Subtitles")]);
    let described = SubtitleFacts { discdb: Some(&dialogue), ..counted(&[Some(1300), Some(1000), Some(1000)]) };
    let expected = [role(1, Sdh, "description"), role(2, Further, "no_mark"), role(3, Regular, "description")];
    assert_eq!(untimed_roles(&title, &described), expected);
    let title = bluray(&[VIDEO, ENGLISH, NAMELESS, ENGLISH]);
    let for_deaf = record_of(&title, &[(1, "English SDH")]);
    let described = SubtitleFacts { discdb: Some(&for_deaf), ..counted(&[Some(1300), Some(1000), Some(1400)]) };
    let expected = [role(1, Sdh, "description"), role(2, Further, "no_mark"), role(3, Regular, "description")];
    assert_eq!(untimed_roles(&title, &described), expected);
}

#[test]
fn a_track_described_as_the_dialogue_is_never_for_the_deaf_by_its_count() {
    use SubtitleRole::{Further, Regular, Sdh};
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let record = record_of(&title, &[(1, "English"), (2, "English")]);
    let roles = |counts: &[Option<usize>]| {
        untimed_roles(&title, &SubtitleFacts { discdb: Some(&record), ..counted(counts) })
    };
    let regular = role(1, Regular, "description");
    let expected = [regular.clone(), role(2, Further, "count"), role(3, Sdh, "count")];
    assert_eq!(roles(&[Some(1000), Some(1400), Some(1300)]), expected);
    let expected = [regular, role(2, Further, "count"), role(3, Further, "count")];
    assert_eq!(roles(&[Some(1000), Some(1400), Some(900)]), expected);
}

#[test]
fn a_short_count_stands_behind_a_track_without_a_count() {
    use SubtitleRole::{Further, Regular, Sdh};
    // KP4-E14: a track of 40 lines is hardly the dialogue.
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let evidence = counted(&[Some(40), None]);
    assert_eq!(untimed_roles(&two, &evidence), [role(1, Further, "count"), role(2, Regular, "no_mark")]);
    let three = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH]);
    let evidence = counted(&[Some(140), None, Some(1000)]);
    let expected = [role(1, Further, "count"), role(2, Further, "no_mark"), role(3, Regular, "count")];
    assert_eq!(untimed_roles(&three, &evidence), expected);
    // Where every count is known the fewest lines are the ordinary one, as for measured tracks.
    let evidence = counted(&[Some(140), Some(1000), Some(1300)]);
    let expected = [role(1, Regular, "count"), role(2, Further, "count"), role(3, Sdh, "count")];
    assert_eq!(untimed_roles(&three, &evidence), expected);
}

#[test]
fn a_track_without_a_count_is_never_called_empty() {
    let flagged = ("pgs", "eng", 4096);
    let made_from_it = ("pgs", "eng", 6144);
    let titles = [
        (bluray(&[VIDEO, ENGLISH, ENGLISH]), counted(&[Some(1000), None])),
        (bluray(&[VIDEO, ENGLISH, ENGLISH]), counted(&[None, None])),
        (
            bluray(&[VIDEO, ENGLISH, made_from_it, NAMELESS, flagged, GERMAN]),
            counted(&[Some(1000), None, None, None, None]),
        ),
        (bluray(&[VIDEO, flagged, flagged]), counted(&[None, None])),
    ];
    for answers in every_mix() {
        for (title, evidence) in &titles {
            let decision = decide(title, evidence, &answers);
            let empty = |why: &SubtitleDrop| {
                matches!(why, SubtitleDrop::NoEvents | SubtitleDrop::DerivedForcedOnlyEmpty)
            };
            assert!(!decision.dropped.iter().any(|(_, why)| empty(why)), "{answers:?}: {:?}", decision.dropped);
            let said = !decision.kept.is_empty() || !decision.reviews.is_empty();
            assert!(said, "{answers:?}: {:?}", decision.dropped);
        }
    }
    let (title, evidence) = &titles[2];
    let decision = decide(title, evidence, &everything());
    assert_eq!(decision.dropped, []);
    assert_eq!(names(&decision)[..2], [(2, "English (Forced)"), (1, "English")]);
    // Two that the disc flags as forced have no dialogue beside them, but nothing is lost while every kind is kept.
    let (title, evidence) = &titles[3];
    let decision = decide(title, evidence, &everything());
    assert_eq!(names(&decision), [(1, "English (Forced)"), (2, "English (Other)")]);
    assert_eq!(decision.reviews, []);
    // A count of 0 is an empty track, and what was measured goes before the count.
    let two = bluray(&[VIDEO, ENGLISH, ENGLISH]);
    let decision = decide(&two, &counted(&[Some(1000), Some(0)]), &everything());
    assert_eq!(decision.dropped, [(2, SubtitleDrop::NoEvents)]);
    let measured = SubtitleFacts {
        events: BTreeMap::from([(2, times(12, 100.0, 60.0))]),
        ..counted(&[Some(1000), Some(900)])
    };
    let decision = decide(&two, &measured, &everything());
    assert_eq!(names(&decision), [(2, "English (Forced)"), (1, "English")]);
    assert_eq!(decision.kept[0].events, Some(12));
}

#[test]
fn counts_only_name_a_track_in_another_language() {
    use SubtitleRole::{Forced, Further, Regular, Sdh};
    let german = |counts: &[Option<usize>], answers: &Answers| {
        let title = bluray(&[&[VIDEO][..], &vec![GERMAN; counts.len()][..]].concat());
        decide(&title, &counted(counts), answers)
    };
    for mut answers in every_mix() {
        answers.subtitle_languages = list(&["deu"]);
        let decision = german(&[Some(1000), Some(1300), Some(40)], &answers);
        let (plain, sdh, other) = ("German", "German (SDH)", "German (Other)");
        // The brief's test calls the short one "German (Forced)" under every answer. KP4-E12 changed that: where the
        // parts in another language are left out it stays too, but as a further track, which never shows by itself.
        let parts = answers.foreign_parts == KeepOrLeave::Keep;
        let (forced, short) = if parts { ("German (Forced)", Forced) } else { (other, Further) };
        let expected =
            if parts { [(3, forced), (1, plain), (2, sdh)] } else { [(1, plain), (2, sdh), (3, forced)] };
        assert_eq!(names(&decision), expected, "{answers:?}");
        assert_eq!(roles_of(&decision), [role(1, Regular, "no_mark"), role(2, Sdh, "count"), role(3, short, "count")]);
        for track in &decision.kept {
            assert_eq!((track.forced, track.hearing_impaired), (parts && track.stream == 3, track.stream == 2));
        }
        assert_eq!((decision.dropped, decision.reviews), (vec![], vec![]));
        for (counts, expected) in [
            // Three full ones, one without a count, and two of one length.
            (&[Some(1000), Some(1300), Some(900)][..], &[plain, plain, plain][..]),
            (&[Some(1000), None], &[plain, plain]),
            (&[Some(1000), Some(1000)], &[plain, plain]),
        ] {
            let decision = german(counts, &answers);
            assert_eq!(names(&decision), (1..).zip(expected.iter().copied()).collect::<Vec<_>>(), "{counts:?}");
        }
    }
    // Two tracks without a language can be in two.
    let nameless = bluray(&[VIDEO, NAMELESS, NAMELESS, NAMELESS]);
    let german_only = chosen(|answers| answers.subtitle_languages = list(&["deu"]));
    let decision = decide(&nameless, &counted(&[Some(1000), Some(1300), Some(40)]), &german_only);
    assert_eq!(names(&decision), [1, 2, 3].map(|stream| (stream, "Unknown language")));
}

#[test]
fn a_mark_goes_before_the_counts_in_another_language() {
    let title = bluray(&[VIDEO, GERMAN, GERMAN, GERMAN, GERMAN, ("pgs", "deu", 4096)]);
    let evidence = |record| SubtitleFacts {
        discdb: Some(record),
        ..counted(&[Some(1000), Some(1300), Some(1200), Some(40), Some(30)])
    };
    let ordinary = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    let for_deaf = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::ForDeaf);
    // The language has a track for the deaf and one for the parts in another language by their marks.
    let record = record_of(&title, &[(3, "German SDH")]);
    assert_eq!(
        names(&decide(&title, &evidence(&record), &everything())),
        [(5, "German (Forced)"), (1, "German"), (2, "German"), (3, "German (SDH)"), (4, "German (Other)")]
    );
    assert_eq!(decide(&title, &evidence(&record), &ordinary).dropped, [(3, SubtitleDrop::NotThatKind)]);
    // One that only its count calls for the deaf takes no other track's place.
    let record = record_of(&title, &[(3, "German")]);
    let decision = decide(&title, &evidence(&record), &for_deaf);
    assert_eq!(names(&decision)[1..], [(1, "German"), (3, "German"), (2, "German (SDH)"), (4, "German (Other)")]);
    assert_eq!(decision.dropped, []);
    // Closed captions are for the deaf by their type.
    let captions = dvd(&[VIDEO, ("vobsub", "deu", 0), ("vobsub", "deu", 0), ("cc", "deu", 0)]);
    let decision = decide(&captions, &counted(&[Some(1000), Some(1300), Some(900)]), &everything());
    assert_eq!(names(&decision), [(1, "German"), (2, "German"), (3, "German (SDH)")]);
}

#[test]
fn a_track_that_is_not_full_is_a_further_one_in_another_language() {
    let (plain, sdh, other) = ("German", "German (SDH)", "German (Other)");
    for answers in every_mix() {
        let short = if answers.foreign_parts == KeepOrLeave::Keep { "German (Forced)" } else { other };
        // An empty one, one that is neither full nor short, and a second short one. All of them stay.
        for (counts, expected) in [
            (&[Some(1000), Some(0)][..], &[plain, other][..]),
            (&[Some(1000), Some(160), Some(1700)], &[plain, other, sdh]),
            (&[Some(30), Some(1000), Some(40)], &[short, plain, other]),
        ] {
            let title = bluray(&[&[VIDEO][..], &vec![GERMAN; counts.len()][..]].concat());
            let decision = decide(&title, &counted(counts), &answers);
            let mut found = names(&decision);
            found.sort_unstable();
            assert_eq!(found, (1..).zip(expected.iter().copied()).collect::<Vec<_>>(), "{counts:?} {answers:?}");
        }
    }
}

#[test]
fn a_track_that_is_not_full_does_not_push_out_the_one_for_the_deaf() {
    let ordinary = chosen(|answers| answers.subtitles_for_deaf = DeafSubtitles::Ordinary);
    let title = bluray(&[VIDEO, GERMAN, GERMAN, GERMAN]);
    let record = record_of(&title, &[(3, "German SDH")]);
    // Two short ones, a partial one and an empty one. Beside a full one the one for the deaf goes.
    for (first, second, for_deaf, stays) in [
        (Some(30), Some(40), Some(1300), true),
        (Some(40), Some(160), Some(2000), true),
        (Some(160), Some(0), Some(2000), true),
        (Some(40), Some(1000), Some(1300), false),
        (Some(40), None, Some(1300), false),
    ] {
        let evidence = SubtitleFacts { discdb: Some(&record), ..counted(&[first, second, for_deaf]) };
        let decision = decide(&title, &evidence, &ordinary);
        let dropped = if stays { vec![] } else { vec![(3, SubtitleDrop::NotThatKind)] };
        assert_eq!(decision.dropped, dropped, "{first:?} {second:?}");
    }
    let two = bluray(&[VIDEO, GERMAN, GERMAN]);
    let record = record_of(&two, &[(2, "German SDH")]);
    let evidence = SubtitleFacts { discdb: Some(&record), ..counted(&[Some(40), Some(1300)]) };
    let decision = decide(&two, &evidence, &ordinary);
    assert_eq!(names(&decision), [(1, "German (Forced)"), (2, "German (SDH)")]);
}

#[test]
fn a_short_track_shows_by_itself_only_as_the_one_for_the_parts() {
    let german = |parts| {
        chosen(|answers| {
            answers.subtitle_languages = list(&["deu"]);
            answers.first_subtitles = FirstSubtitles::Language(code("deu"));
            answers.foreign_parts = parts;
        })
    };
    // Streams 2 to 5: two short ones, a partial one and a full one.
    let shown = |sound: &'static str, answers: &Answers| {
        let title = bluray(&[VIDEO, ("audio", sound, 0), GERMAN, GERMAN, GERMAN, GERMAN]);
        let counts = [(2, Some(30)), (3, Some(40)), (4, Some(160)), (5, Some(2000))];
        let evidence = SubtitleFacts { counts: BTreeMap::from(counts), ..SubtitleFacts::default() };
        let work = wanted_languages(None);
        let every_sound = Answers { sound_languages: SoundLanguages::Every, ..answers.clone() };
        let audio = decide_audio(&title, &work, &AudioFacts::default(), &every_sound);
        let decision = decide(&title, &evidence, answers);
        let tracks = layout(&title, &work, &audio, &decision, answers).tracks;
        let of = |flag: fn(&OutputTrack) -> bool| -> Vec<u32> {
            let subtitles = tracks.iter().filter(|track| track.kind == StreamKind::Subtitles);
            subtitles.filter(|track| flag(track)).map(|track| track.stream).collect()
        };
        (of(|track| track.default), of(|track| track.forced))
    };
    let (keep, leave_out) = (german(KeepOrLeave::Keep), german(KeepOrLeave::LeaveOut));
    // KP4-E12: where the user wants none for the parts in another language, no short one shows by itself.
    assert_eq!(shown("deu", &leave_out), (vec![], vec![]));
    assert_eq!(shown("eng", &leave_out), (vec![5], vec![]));
    assert_eq!(shown("deu", &keep), (vec![2], vec![2]));
    assert_eq!(shown("eng", &keep), (vec![5], vec![2]));
}

/// Two English tracks and three German ones, with the times of the English ones and with the times of all, and without
/// the file's counts.
fn timed_in_two_languages<'a>() -> (Title, SubtitleFacts<'a>, SubtitleFacts<'a>) {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH, GERMAN, GERMAN, GERMAN]);
    let english = facts(vec![(1, regular_events()), (2, sdh_events())]);
    let mut all = english.clone();
    all.events.extend([(3, regular_events()), (4, times(40, 100.0, 60.0)), (5, sdh_events())]);
    (title, english, all)
}

#[test]
fn what_was_timed_counts_in_every_language() {
    // KP4-E13: step 10 times every subtitle track, so the German ones are named by it also without the file's counts.
    let (title, _, all) = timed_in_two_languages();
    assert_eq!(
        names(&decide(&title, &all, &everything()))[2..],
        [(4, "German (Forced)"), (3, "German"), (5, "German (SDH)")]
    );
}

#[test]
fn the_rules_from_before_the_choices_do_not_see_times_in_another_language() {
    let (title, english, all) = timed_in_two_languages();
    assert_eq!(decide(&title, &all, &today()), decide(&title, &english, &today()));
}

#[test]
fn counts_change_nothing_for_tracks_that_were_timed() {
    let title = bluray(&[VIDEO, ENGLISH, ENGLISH, ENGLISH, NAMELESS]);
    let short = || times(140, 10.0, 6.0);
    // One dialogue, one of its tracks short; a commentary; and a pair in between.
    let (a, b) = between_events();
    for events in [
        vec![(1, short()), (2, regular_events()), (3, sdh_events()), (4, third_events())],
        vec![(1, other_events()), (2, regular_events()), (3, sdh_events()), (4, times(20, 100.0, 60.0))],
        vec![(1, a), (2, b), (3, vec![]), (4, regular_events())],
    ] {
        let timed = facts(events);
        for counts in [[Some(1300), Some(40), None, Some(1000)], [None, None, Some(700), Some(0)]] {
            let with = SubtitleFacts { counts: (1..).zip(counts).collect(), ..timed.clone() };
            for answers in every_mix() {
                assert_eq!(decide(&title, &with, &answers), decide(&title, &timed, &answers), "{counts:?}");
            }
        }
    }
}
