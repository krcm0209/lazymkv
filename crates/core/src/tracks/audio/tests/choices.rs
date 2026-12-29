//! Tests of the sound rule over the user's answers (the what-to-keep design, parts 5.1 and 9.2 to 9.4).

use super::*;
use crate::keep::{KeepOrLeave, Language, SoundLanguages, SoundTracks};

/// Every language, the film's own first, the most speakers first, every track and every kind kept.
fn everything() -> Answers {
    Answers {
        sound_languages: SoundLanguages::Every,
        sound_tracks: SoundTracks::Every,
        commentaries: KeepOrLeave::Keep,
        sound_for_blind: KeepOrLeave::Keep,
        music_only: KeepOrLeave::Keep,
        picture_in_picture: KeepOrLeave::Keep,
        simpler_copy: KeepOrLeave::Keep,
        same_track_twice: KeepOrLeave::Keep,
        first_language: Language::Own,
        first_track: FirstTrack::Speakers,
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

/// The decision with these answers, for a work whose TMDb original language is `original`.
fn decide_chosen(title: &Title, original: Option<&str>, facts: &AudioFacts<'_>, answers: &Answers) -> AudioDecision {
    decide_audio(title, &wanted_languages(original), facts, answers)
}

/// A list of languages, each given by its code, "own" for the film's own.
fn list(languages: &[&str]) -> SoundLanguages {
    let language = |code: &&str| if *code == "own" { Language::Own } else { Language::Code(code.to_string()) };
    SoundLanguages::List(languages.iter().map(language).collect())
}

/// What the kept tracks are, in final order.
fn kinds(decision: &AudioDecision) -> Vec<Option<SoundKind>> {
    decision.kept.iter().map(|track| track.kind).collect()
}

/// The kept tracks' language groups, in final order.
fn groups(decision: &AudioDecision) -> Vec<LangGroup> {
    decision.kept.iter().map(|track| track.group).collect()
}

/// Whether each kept track is the first of its language on the disc, in final order.
fn firsts(decision: &AudioDecision) -> Vec<bool> {
    decision.kept.iter().map(|track| track.first_of_language).collect()
}

/// An English Dolby Digital stereo track at 192 kb/s with these flags.
fn flagged(flags: &'static str) -> Attrs {
    with(dd("eng", "2", "192 Kb/s"), 22, flags)
}

/// TheDiscDB's record of a video stream and English Dolby Digital tracks, each given by its channels in words and its
/// description ("" for none).
fn record_of(tracks: &[(&str, &str)]) -> DiscDbTitle {
    let mut listed = vec![json!({"index": 0, "type": "Video", "name": "Mpeg4 AVC High@L4.1"})];
    for (index, (audio_type, description)) in tracks.iter().enumerate() {
        listed.push(json!({"index": index + 1, "type": "Audio", "name": "Dolby Digital", "audio_type": audio_type,
                           "language_code": "eng", "language": "English", "description": description}));
    }
    serde_json::from_value(json!({"index": 0, "tracks": listed})).unwrap()
}

/// Facts with these verdicts of the content rule, measured against stream `reference`.
fn measured(verdicts: &[(u32, Verdict)], reference: u32) -> AudioFacts<'static> {
    AudioFacts {
        verdicts: verdicts.iter().copied().collect(),
        verdict_reference: Some(reference),
        ..AudioFacts::default()
    }
}

/// The user's "keep" on one stream, at this place among the kept tracks.
fn keep(stream: u32, order: u32) -> BTreeMap<u32, AudioOverride> {
    BTreeMap::from([(stream, AudioOverride::Keep { order: Some(order), default: false })])
}

/// The answers `everything()` but commentaries, which are left out, with an edit.
fn no_commentaries(edit: impl FnOnce(&mut Answers)) -> Answers {
    let mut answers = chosen(|answers| answers.commentaries = KeepOrLeave::LeaveOut);
    edit(&mut answers);
    answers
}

/// French (stream 1) and English (2) Dolby Digital 5.1 at 640 kb/s, and an English stereo track (3).
fn dubbed_title() -> Title {
    title_of(&[video(), dd("fra", "6", "640 Kb/s"), dd("eng", "6", "640 Kb/s"), dd("eng", "2", "224 Kb/s")])
}

/// Made-up packet MD5s that make streams 1 and 2 of `dubbed_title` the same track.
fn dubbed_md5() -> BTreeMap<u32, String> {
    let same = |stream| (stream, "dddd0000000000000000000000000004".to_string());
    BTreeMap::from([same(1), same(2), (3, "eeee0000000000000000000000000005".to_string())])
}

/// Facts in which the menu gives these streams these roles, and no other fact.
fn named_by_menu(roles: &[(u32, AudioRole)]) -> AudioFacts<'static> {
    let menu = roles.iter().map(|(stream, role)| (*stream, confirmed(*role, &["c010"], &["AUDIO: Commentary"])));
    AudioFacts { menu: menu.collect(), ..AudioFacts::default() }
}

/// The note on stream 1 as the reference that the menu calls something else.
const CONFLICT_ON_1: Option<(Note, Option<u32>)> = Some((Note::MenuReferenceConflict, Some(1)));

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

#[test]
fn a_kept_commentary_is_named_stands_last_and_never_plays_first() {
    let title = title_of(&[video(), flagged("1"), truehd("eng", "8")]);
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![2, 1]);
    assert_eq!(names(&decision), vec!["TrueHD 7.1", "Commentary (Dolby Digital 2.0)"]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary)]);
    assert_eq!(defaults(&decision), vec![true, false]);
    assert_eq!(originals(&decision), vec![true, false]);
    // The film's own track is the first of its language, and the commentary is no "possible" one.
    assert_eq!(firsts(&decision), vec![true, false]);
    assert_eq!(decision.reference, Some(2));
    assert_eq!(decision.dropped, Vec::new());
    assert_eq!(decision.notes, Vec::new());
    assert_eq!(decision.reviews, Vec::new());
    // Alone it is not the film's sound: nothing plays by itself and the job is held (KP1-R6).
    let alone = title_of(&[video(), flagged("1")]);
    let decision = decide_chosen(&alone, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![1]);
    assert_eq!(defaults(&decision), vec![false]);
    assert_eq!(decision.reference, None);
    assert_eq!(decision.reviews, vec![ReviewReason::NoWantedAudio]);
}

#[test]
fn each_kind_has_its_name() {
    let stereo = || dd("eng", "2", "192 Kb/s");
    let title = title_of(&[video(), dd("eng", "6", "640 Kb/s"), flagged("4"), flagged("512"), stereo(), stereo()]);
    let record = record_of(&[
        ("Surround 5.1", "English"),
        ("Stereo", ""),
        ("Stereo", ""),
        ("Stereo", "Isolated Score"),
        ("Stereo", "Music and Effects"),
    ]);
    let facts = AudioFacts { discdb: Some(&record), ..AudioFacts::default() };
    let decision = decide_chosen(&title, Some("en"), &facts, &everything());
    assert_eq!(order_of(&decision), vec![1, 2, 3, 4, 5]);
    assert_eq!(
        names(&decision),
        vec![
            "Dolby Digital 5.1",
            "Audio description (Dolby Digital 2.0)",
            "Picture in picture (Dolby Digital 2.0)",
            "Music only (Dolby Digital 2.0)",
            "Music and effects (Dolby Digital 2.0)",
        ]
    );
    assert_eq!(
        kinds(&decision),
        vec![
            None,
            Some(SoundKind::AudioDescription),
            Some(SoundKind::PictureInPicture),
            Some(SoundKind::MusicOnly),
            Some(SoundKind::MusicAndEffects),
        ]
    );
    assert_eq!(decision.notes, Vec::new());
}

#[test]
fn a_track_of_two_kinds_is_left_out_when_one_of_them_is() {
    let title = title_of(&[video(), dd("eng", "6", "640 Kb/s"), flagged("5")]);
    let no_blind = chosen(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &no_blind);
    assert_eq!(decision.dropped, vec![(2, AudioDrop::Flagged { flags: 4 })]);
    let both = decide_chosen(&title, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(names(&both), vec!["Dolby Digital 5.1", "Commentary (Dolby Digital 2.0)"]);
    // The same for a description that names two kinds.
    let title = title_of(&[video(), dd("eng", "6", "640 Kb/s"), dd("eng", "2", "192 Kb/s")]);
    let record = record_of(&[("Surround 5.1", "English"), ("Stereo", "Commentary, Descriptive Audio")]);
    let facts = AudioFacts { discdb: Some(&record), ..AudioFacts::default() };
    let decision = decide_chosen(&title, Some("en"), &facts, &no_blind);
    assert_eq!(decision.dropped, vec![(2, AudioDrop::Described { kind: DescriptionKind::AudioDescription })]);
    let both = decide_chosen(&title, Some("en"), &facts, &everything());
    assert_eq!(kinds(&both), vec![None, Some(SoundKind::Commentary)]);
}

#[test]
fn a_commentary_in_a_language_not_chosen_is_left_out() {
    let french = with(dd("fra", "2", "192 Kb/s"), 22, "1");
    let nameless = dd("", "2", "192 Kb/s");
    let title = title_of(&[video(), flagged("1"), dd("eng", "6", "640 Kb/s"), french, flagged("2"), nameless]);
    let answers = chosen(|answers| answers.sound_languages = list(&["own"]));
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &answers);
    assert_eq!(order_of(&decision), vec![2, 5, 1, 4]);
    assert_eq!(kinds(&decision), vec![None, None, Some(SoundKind::Commentary), Some(SoundKind::Commentary)]);
    assert_eq!(decision.dropped, vec![(3, AudioDrop::UnwantedLanguage)]);
}

#[test]
fn only_the_chosen_languages_are_kept() {
    let surround = |language| dd(language, "6", "640 Kb/s");
    let title = title_of(&[video(), surround("spa"), surround("deu"), surround("eng"), surround("")]);
    let answers = chosen(|answers| answers.sound_languages = list(&["deu"]));
    let decision = decide_chosen(&title, Some("es"), &AudioFacts::default(), &answers);
    assert_eq!(order_of(&decision), vec![2, 4]);
    assert_eq!(groups(&decision), vec![LangGroup::Other, LangGroup::NoLanguage]);
    assert_eq!(originals(&decision), vec![false, false]);
    assert_eq!(decision.dropped, vec![(1, AudioDrop::UnwantedLanguage), (3, AudioDrop::UnwantedLanguage)]);
}

#[test]
fn every_language_is_kept_with_the_first_one_leading() {
    let surround = |language| dd(language, "6", "640 Kb/s");
    let title = title_of(&[video(), surround("fra"), surround("spa"), surround("deu")]);
    let answers = chosen(|answers| answers.first_language = Language::Code("deu".to_string()));
    let decision = decide_chosen(&title, Some("es"), &AudioFacts::default(), &answers);
    let languages: Vec<Option<&str>> = decision.kept.iter().map(|track| track.language.as_deref()).collect();
    assert_eq!(languages, vec![Some("deu"), Some("spa"), Some("fra")]);
    assert_eq!(defaults(&decision), vec![true, false, false]);
    assert_eq!(originals(&decision), vec![false, true, false]);
    assert_eq!(decision.dropped, Vec::new());
}

#[test]
fn without_the_first_language_the_film_s_own_plays_first_and_no_dub() {
    let title = title_of(&[video(), dd("eng", "6", "640 Kb/s"), dd("jpn", "6", "640 Kb/s")]);
    let answers = chosen(|answers| answers.first_language = Language::Code("deu".to_string()));
    let decision = decide_chosen(&title, Some("ja"), &AudioFacts::default(), &answers);
    assert_eq!(order_of(&decision), vec![2, 1]);
    assert_eq!(defaults(&decision), vec![true, false]);
    assert_eq!(originals(&decision), vec![true, false]);
}

#[test]
fn a_simpler_copy_follows_its_track_and_never_outlives_it() {
    let title = office_title_1();
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![1, 2, 3, 4]);
    let copy = Some(SoundKind::SimplerCopy);
    assert_eq!(kinds(&decision), vec![None, copy, None, copy]);
    assert_eq!(names(&decision), vec!["DTS-HD MA 5.1", "DTS 5.1", "DTS-HD MA 5.1", "DTS 5.1"]);
    assert_eq!(originals(&decision), vec![true, false, true, false]);
    assert_eq!(defaults(&decision), vec![true, false, false, false]);
    let reviewed = BTreeMap::from([(3, AudioOverride::Drop)]);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
    let decision = decide_chosen(&title, Some("en"), &facts, &everything());
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.dropped, vec![(3, AudioDrop::Reviewed), (4, AudioDrop::Derived)]);
    // Left out as copies, and without a track they were made from.
    let no_copies = chosen(|answers| answers.simpler_copy = KeepOrLeave::LeaveOut);
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &no_copies);
    assert_eq!(decision.dropped, vec![(2, AudioDrop::Derived), (4, AudioDrop::Derived)]);
    let orphan = title_of(&[video(), dts_hd_ma("fra", "6"), with(dts("eng", "6", "1.5 Mb/s"), 22, "2304")]);
    let decision = decide_chosen(&orphan, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(decision.dropped, vec![(2, AudioDrop::Derived)]);
}

#[test]
fn a_simpler_copy_of_a_commentary_stands_after_it_and_goes_with_it() {
    let own = with(dts_hd_ma("eng", "6"), 22, "1024");
    let core = |flags| with(dts("eng", "2", "1.5 Mb/s"), 22, flags);
    let title = |copy| title_of(&[video(), with(dts_hd_ma("eng", "2"), 22, "1025"), core(copy), own.clone()]);
    let no_commentaries = chosen(|answers| answers.commentaries = KeepOrLeave::LeaveOut);
    let copy_only = title("2304");
    let decision = decide_chosen(&copy_only, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![3, 1, 2]);
    assert_eq!(names(&decision), vec!["DTS-HD MA 5.1", "Commentary (DTS-HD MA 2.0)", "Commentary (DTS 2.0)"]);
    let decision = decide_chosen(&copy_only, Some("en"), &AudioFacts::default(), &no_commentaries);
    assert_eq!(decision.dropped, vec![(1, AudioDrop::Flagged { flags: 1 }), (2, AudioDrop::Derived)]);
    // A copy that is marked too is called what it is (KP1-R7).
    let decision = decide_chosen(&title("2305"), Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![3, 1, 2]);
    assert_eq!(names(&decision)[2], "Commentary (DTS 2.0)");
}

#[test]
fn a_simpler_copy_says_what_its_track_is() {
    let title = |track_flags, copy_flags| {
        let copy = with(dts("eng", "2", "768 Kb/s"), 22, copy_flags);
        title_of(&[video(), dd("eng", "6", "640 Kb/s"), flagged(track_flags), copy])
    };
    let open = title("0", "2048");
    let own = decide_chosen(&open, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(names(&own), vec!["Dolby Digital 5.1", "Dolby Digital 2.0", "DTS 2.0"]);
    assert_eq!(kinds(&own), vec![None, None, Some(SoundKind::SimplerCopy)]);
    // Only TheDiscDB, only the menu, only the user names the track (KP1-E23).
    let record = record_of(&[("Surround 5.1", ""), ("Stereo", "Commentary")]);
    let word = BTreeMap::from([(2, AudioOverride::Commentary)]);
    for facts in [
        AudioFacts { discdb: Some(&record), ..AudioFacts::default() },
        named_by_menu(&[(2, AudioRole::Commentary)]),
        AudioFacts { reviewed: Some(&word), ..AudioFacts::default() },
    ] {
        let decision = decide_chosen(&open, Some("en"), &facts, &everything());
        assert_eq!(order_of(&decision), vec![1, 2, 3]);
        let commentary = Some(SoundKind::Commentary);
        assert_eq!(kinds(&decision), vec![None, commentary, commentary], "{facts:?}");
        assert_eq!(names(&decision)[1..], ["Commentary (Dolby Digital 2.0)", "Commentary (DTS 2.0)"]);
    }
    // A copy that is marked itself has the first of its own kinds and its track's.
    let (commentary, blind) = (Some(SoundKind::Commentary), Some(SoundKind::AudioDescription));
    for (track_flags, copy_flags, expected) in [
        ("4", "2048", [None, blind, blind]),
        ("1", "2052", [None, commentary, commentary]),
        ("4", "2049", [None, blind, commentary]),
        ("0", "2052", [None, None, blind]),
    ] {
        let title = title(track_flags, copy_flags);
        let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &everything());
        assert_eq!(kinds(&decision), expected, "{track_flags}, {copy_flags}");
    }
}

#[test]
fn the_same_track_twice_is_kept_only_when_asked() {
    let title = office_title_1();
    let facts = AudioFacts { md5: twin_md5(), ..AudioFacts::default() };
    let decision = decide_chosen(&title, Some("en"), &facts, &everything());
    assert_eq!(order_of(&decision), vec![1, 2, 3, 4]);
    assert_eq!(decision.dropped, Vec::new());
    let once = chosen(|answers| answers.same_track_twice = KeepOrLeave::LeaveOut);
    let decision = decide_chosen(&title, Some("en"), &facts, &once);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.dropped, vec![(3, AudioDrop::Duplicate { of: 1 }), (4, AudioDrop::Derived)]);
    // A copy makes no later track a "same track twice", and is none itself (KP1-R5).
    let copy = with(dts("eng", "6", "1.5 Mb/s"), 22, "2304");
    let title = title_of(&[video(), dts_hd_ma("eng", "6"), copy.clone(), dts("eng", "6", "1.5 Mb/s"), copy]);
    let same = |stream| (stream, "cccc0000000000000000000000000003".to_string());
    let facts = AudioFacts { md5: BTreeMap::from([same(2), same(3), same(4)]), ..AudioFacts::default() };
    let decision = decide_chosen(&title, Some("en"), &facts, &once);
    assert_eq!(order_of(&decision), vec![1, 2, 3, 4]);
}

#[test]
fn the_user_s_word_commentary_follows_the_general_answer() {
    let title = verdict_title();
    let second = signature(&title.streams, 2);
    let entries = vec![AudioOverrideEntry { signature: second, action: AudioOverride::Commentary, by: None }];
    let word = BTreeMap::from([(2, AudioOverride::Commentary)]);
    let no_commentaries = chosen(|answers| answers.commentaries = KeepOrLeave::LeaveOut);
    let in_review = AudioFacts { reviewed: Some(&word), ..AudioFacts::default() };
    let in_a_file = AudioFacts { remembered: Some(entries.as_slice()), ..AudioFacts::default() };
    for (facts, before) in [(&in_review, AudioDrop::Reviewed), (&in_a_file, AudioDrop::Remembered)] {
        let decision = decide_chosen(&title, Some("en"), facts, &everything());
        assert_eq!(order_of(&decision), vec![1, 3, 2]);
        assert_eq!(names(&decision), vec!["TrueHD 7.1", "Dolby Digital 2.0", "Commentary (Dolby Digital 5.1)"]);
        assert_eq!(kinds(&decision), vec![None, None, Some(SoundKind::Commentary)]);
        let decision = decide_chosen(&title, Some("en"), facts, &no_commentaries);
        assert_eq!(decision.dropped, vec![(2, AudioDrop::SaidCommentary)]);
        assert_eq!(decide_with(&title, facts).dropped, vec![(2, before)]);
    }
    // The word makes it a commentary and nothing else (KP1-R4): no mark counts beside it, the language does.
    let french = dd("fra", "2", "192 Kb/s");
    let copy = with(dts("eng", "6", "1.5 Mb/s"), 22, "2304");
    let title = title_of(&[video(), dts_hd_ma("eng", "6"), copy, flagged("4"), flagged("512"), french]);
    let word: BTreeMap<u32, AudioOverride> = (2..=5).map(|stream| (stream, AudioOverride::Commentary)).collect();
    let facts = AudioFacts { reviewed: Some(&word), ..AudioFacts::default() };
    let only_commentaries = chosen(|answers| {
        answers.sound_languages = list(&["eng"]);
        answers.sound_for_blind = KeepOrLeave::LeaveOut;
        answers.picture_in_picture = KeepOrLeave::LeaveOut;
        answers.simpler_copy = KeepOrLeave::LeaveOut;
    });
    let decision = decide_chosen(&title, Some("en"), &facts, &only_commentaries);
    assert_eq!(order_of(&decision), vec![1, 2, 3, 4]);
    let commentary = Some(SoundKind::Commentary);
    assert_eq!(kinds(&decision), vec![None, commentary, commentary, commentary]);
    assert_eq!(decision.dropped, vec![(5, AudioDrop::UnwantedLanguage)]);
}

#[test]
fn today_the_marks_speak_before_the_user_s_word() {
    let title =
        title_of(&[video(), dd("eng", "6", "640 Kb/s"), flagged("4"), flagged("512"), dd("eng", "2", "192 Kb/s")]);
    let described = ("Stereo", "Descriptive Audio");
    let record = record_of(&[("Surround 5.1", "English"), ("Stereo", ""), ("Stereo", ""), described]);
    let word: BTreeMap<u32, AudioOverride> = (2..=4).map(|stream| (stream, AudioOverride::Commentary)).collect();
    let facts = AudioFacts { discdb: Some(&record), reviewed: Some(&word), ..AudioFacts::default() };
    assert_eq!(
        decide_with(&title, &facts).dropped,
        vec![
            (2, AudioDrop::Flagged { flags: 4 }),
            (3, AudioDrop::Secondary),
            (4, AudioDrop::Described { kind: DescriptionKind::AudioDescription }),
        ]
    );
}

#[test]
fn a_marked_track_the_user_kept_is_the_film_s_own_sound() {
    let title = title_of(&[video(), truehd("eng", "8"), flagged("1")]);
    let reviewed = BTreeMap::from([(2, AudioOverride::Keep { order: Some(1), default: false })]);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
    let no_commentaries = chosen(|answers| answers.commentaries = KeepOrLeave::LeaveOut);
    for answers in [everything(), no_commentaries, today()] {
        let decision = decide_chosen(&title, Some("en"), &facts, &answers);
        assert_eq!(names(&decision), vec!["TrueHD 7.1", "Dolby Digital 2.0"]);
        assert_eq!(kinds(&decision), vec![None, None]);
        assert_eq!(originals(&decision), vec![true, true]);
    }
}

#[test]
fn a_track_the_user_adds_stands_before_a_kept_commentary() {
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), flagged("1")]);
    let reviewed = BTreeMap::from([(1, AudioOverride::Keep { order: Some(1), default: false })]);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
    let answers = chosen(|answers| answers.sound_languages = list(&["eng"]));
    let decision = decide_chosen(&title, Some("es"), &facts, &answers);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary)]);
    assert_eq!(defaults(&decision), vec![true, false]);
}

#[test]
fn two_other_languages_are_not_compared_in_one_note() {
    let title = |second| title_of(&[video(), dd("deu", "6", "640 Kb/s"), lpcm(second, "2", "24", "48000")]);
    let compared = |second| {
        let decision = decide_chosen(&title(second), Some("en"), &AudioFacts::default(), &everything());
        assert_eq!(order_of(&decision), vec![1, 2]);
        noted(&decision)
    };
    assert_eq!(compared("fra"), Vec::new());
    assert_eq!(compared("deu"), vec![(Note::LosslessOriginalAvailable, None), (Note::LossyBeforeLossless, Some(1))]);
}

#[test]
fn today_both_spellings_of_english_are_one_group() {
    let title = title_of(&[video(), dd("en", "2", "192 Kb/s"), dd("spa", "6", "448 Kb/s"), truehd("eng", "8")]);
    let decision = decide(&title, Some("es"));
    assert_eq!(order_of(&decision), vec![2, 3, 1]);
    assert_eq!(groups(&decision), vec![LangGroup::Original, LangGroup::English, LangGroup::English]);
    assert_eq!(firsts(&decision), vec![true, false, true]);
    assert_eq!(decision.reference, Some(2));
    assert_eq!(decision.notes, Vec::new());
    assert_eq!(decision.reviews, Vec::new());
}

#[test]
fn today_kept_tracks_in_unwanted_languages_are_one_group_with_those_without_one() {
    let title = title_of(&[
        video(),
        dd("und", "2", "192 Kb/s"),
        lpcm("deu", "2", "24", "48000"),
        dd("fra", "6", "640 Kb/s"),
        dd("eng", "6", "448 Kb/s"),
    ]);
    let reviewed = BTreeMap::from([
        (2, AudioOverride::Keep { order: Some(2), default: false }),
        (3, AudioOverride::Keep { order: Some(1), default: false }),
    ]);
    let decision = with_overrides(&title, None, Some(&reviewed));
    assert_eq!(order_of(&decision), vec![4, 3, 2, 1]);
    let none = LangGroup::NoLanguage;
    assert_eq!(groups(&decision), vec![LangGroup::English, none, none, none]);
    assert_eq!(firsts(&decision), vec![true, false, false, true]);
    assert_eq!(
        noted(&decision),
        vec![(Note::LosslessOriginalAvailable, None), (Note::LossyBeforeLossless, Some(3))]
    );
    assert_eq!(decision.reviews, Vec::new());
}

#[test]
fn today_s_reference_stays() {
    for (title, reference) in [(verdict_title(), Some(1)), (menu_title(), Some(1)), (no_language_title(), None)] {
        assert_eq!(decide(&title, Some("en")).reference, reference);
    }
    let twins = AudioFacts { md5: twin_md5(), ..AudioFacts::default() };
    assert_eq!(decide_with(&office_title_1(), &twins).reference, Some(1));
    let twins = AudioFacts { md5: dubbed_md5(), ..AudioFacts::default() };
    assert_eq!(decide_with(&dubbed_title(), &twins).reference, Some(2));
}

#[test]
fn today_s_reference_is_a_kept_track_and_the_chosen_one_the_title_s() {
    let title =
        title_of(&[video(), dd("eng", "6", "640 Kb/s"), dd("spa", "6", "640 Kb/s"), dd("spa", "2", "224 Kb/s")]);
    let facts = AudioFacts { md5: dubbed_md5(), ..AudioFacts::default() };
    let once = chosen(|answers| answers.same_track_twice = KeepOrLeave::LeaveOut);
    let second_copy = vec![(2, AudioDrop::Duplicate { of: 1 })];
    for (answers, dropped, reference) in [(today(), second_copy, Some(3)), (once, Vec::new(), Some(2))] {
        let decision = decide_chosen(&title, Some("es"), &facts, &answers);
        assert_eq!(decision.dropped, dropped);
        assert_eq!(decision.reference, reference);
    }
}

#[test]
fn the_film_s_main_sound_is_never_the_second_copy() {
    let surround = |language| dd(language, "6", "640 Kb/s");
    let title =
        title_of(&[video(), surround("fra"), surround("eng"), truehd("fra", "8"), dd("eng", "2", "224 Kb/s")]);
    let facts = AudioFacts { md5: dubbed_md5(), ..AudioFacts::default() };
    let once = |tracks| {
        chosen(|answers| {
            answers.same_track_twice = KeepOrLeave::LeaveOut;
            answers.sound_tracks = tracks;
        })
    };
    let decision = decide_chosen(&title, Some("en"), &facts, &once(SoundTracks::First));
    assert_eq!((decision.reference, order_of(&decision)), (Some(2), vec![2, 3]));
    assert_eq!(decision.dropped, vec![(1, AudioDrop::NotFirst), (4, AudioDrop::NotFirst)]);
    let decision = decide_chosen(&title, Some("en"), &facts, &once(SoundTracks::Every));
    assert_eq!((order_of(&decision), decision.dropped), (vec![2, 4, 3, 1], Vec::new()));
    // A later track with its packets is still a second copy, and of this track.
    let title = title_of(&[video(), surround("fra"), surround("eng"), surround("deu")]);
    let same = |stream| (stream, "dddd0000000000000000000000000004".to_string());
    let facts = AudioFacts { md5: BTreeMap::from([same(1), same(2), same(3)]), ..AudioFacts::default() };
    let decision = decide_chosen(&title, Some("en"), &facts, &once(SoundTracks::Every));
    assert_eq!(order_of(&decision), vec![2, 1]);
    assert_eq!(decision.dropped, vec![(3, AudioDrop::Duplicate { of: 2 })]);
}

#[test]
fn the_reference_is_the_same_before_and_after_the_measuring() {
    let once = chosen(|answers| answers.same_track_twice = KeepOrLeave::LeaveOut);
    let english = wanted_languages(Some("en"));
    for (title, md5, expected) in [(dubbed_title(), dubbed_md5(), 2), (office_title_1(), twin_md5(), 1)] {
        let role = || confirmed(AudioRole::Commentary, &["c010"], &["AUDIO: Commentary"]);
        let menu = BTreeMap::from([(expected, role()), (3, role())]);
        let verdicts = measured(&[(1, Verdict::Commentary), (3, Verdict::ReferenceUnclear)], 2);
        for facts in [
            AudioFacts::default(),
            AudioFacts { md5: md5.clone(), ..AudioFacts::default() },
            AudioFacts { veto_holds: true, ..verdicts.clone() },
            AudioFacts { menu: menu.clone(), menu_play: Some(1), ..AudioFacts::default() },
            AudioFacts { md5, menu, ..verdicts },
        ] {
            for answers in [&everything(), &once] {
                assert_eq!(reference(&title, &english, &facts, answers), Some(expected), "{facts:?}");
                assert_eq!(decide_chosen(&title, Some("en"), &facts, answers).reference, Some(expected), "{facts:?}");
            }
        }
    }
    // It is kept also where an earlier track is the same one (KP1-E22).
    let facts = AudioFacts { md5: dubbed_md5(), ..AudioFacts::default() };
    let decision = decide_chosen(&dubbed_title(), Some("en"), &facts, &once);
    assert_eq!((order_of(&decision), decision.dropped), (vec![2, 3, 1], Vec::new()));
    assert_eq!(decision.reference, Some(2));
}

#[test]
fn the_reference_is_the_film_s_own_language_also_when_it_is_left_out() {
    let title = title_of(&[video(), truehd("spa", "6"), dd("deu", "6", "640 Kb/s")]);
    let answers = chosen(|answers| answers.sound_languages = list(&["deu"]));
    let decision = decide_chosen(&title, Some("es"), &AudioFacts::default(), &answers);
    assert_eq!(order_of(&decision), vec![2]);
    assert_eq!(decision.reference, Some(1));
    // Never one that the user dropped or called a commentary, and never one that a mark names.
    for word in [AudioOverride::Drop, AudioOverride::Commentary] {
        let reviewed = BTreeMap::from([(1, word)]);
        let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
        assert_eq!(reference(&title, &wanted_languages(Some("es")), &facts, &answers), Some(2));
    }
    let marked = title_of(&[video(), with(truehd("spa", "6"), 22, "1"), dd("deu", "6", "640 Kb/s")]);
    assert_eq!(decide_chosen(&marked, Some("es"), &AudioFacts::default(), &answers).reference, Some(2));
    // But for one the user kept: the word outranks the mark.
    let reviewed = keep(1, 0);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
    assert_eq!(decide_chosen(&marked, Some("es"), &facts, &answers).reference, Some(1));
}

#[test]
fn a_commentary_the_user_adds_is_not_what_others_are_measured_against() {
    let title = title_of(&[
        video(),
        dd("spa", "6", "640 Kb/s"),
        with(truehd("spa", "2"), 22, "1"),
        dts_hd_ma("eng", "6"),
        dd("eng", "6", "640 Kb/s"),
    ]);
    let answers = no_commentaries(|answers| {
        answers.sound_tracks = SoundTracks::First;
        answers.first_track = FirstTrack::Quality;
    });
    let facts = measured(&[(3, Verdict::Commentary), (4, Verdict::Keep)], 1);
    let decision = decide_chosen(&title, Some("es"), &facts, &answers);
    assert_eq!((decision.reference, order_of(&decision)), (Some(1), vec![1, 4]));
    let reviewed = keep(2, 1);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..facts };
    let decision = decide_chosen(&title, Some("es"), &facts, &answers);
    assert_eq!((decision.reference, order_of(&decision)), (Some(1), vec![1, 2, 4]));
    assert_eq!(decision.dropped, vec![(3, AudioDrop::NotFirst)]);
    assert_eq!(decision.reviews, Vec::new());
    // Nor is a simpler copy, nor a marked track of another chosen language; both stand behind the unmarked ones.
    let reference_with = |second: Attrs, third: Attrs, original| {
        let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), second, third]);
        reference(&title, &wanted_languages(Some(original)), &facts, &answers)
    };
    let english = || dd("eng", "6", "448 Kb/s");
    assert_eq!(reference_with(with(dd("spa", "8", "640 Kb/s"), 22, "2048"), english(), "es"), Some(1));
    assert_eq!(reference_with(with(truehd("spa", "8"), 22, "1"), english(), "fr"), Some(1));
    // A kept marked track of the film's own language still stands before every other language.
    assert_eq!(reference_with(with(dd("eng", "2", "192 Kb/s"), 22, "1"), dd("deu", "6", "640 Kb/s"), "en"), Some(2));
}

#[test]
fn without_the_own_language_the_reference_is_the_first_chosen_one() {
    let surround = |language| dd(language, "6", "640 Kb/s");
    let title = title_of(&[video(), surround(""), truehd("fra", "8"), surround("eng"), surround("deu")]);
    let reference_with = |languages: &[&str]| {
        let answers = chosen(|answers| answers.sound_languages = list(languages));
        decide_chosen(&title, Some("es"), &AudioFacts::default(), &answers).reference
    };
    assert_eq!(reference_with(&["own", "deu", "eng"]), Some(4));
    assert_eq!(reference_with(&["own", "eng", "deu"]), Some(3));
    // A track without a language never is, nor one in a language that is neither chosen nor the film's own.
    assert_eq!(reference_with(&["own"]), None);
}

/// KP4-R2: nobody knows the film's own language, and the answers name other languages only.
#[test]
fn an_unknown_own_language_leaves_the_first_track_not_named_to_measure_against() {
    let german = |answers: &mut Answers| answers.sound_languages = list(&["deu"]);
    let title = title_of(&[video(), dd("eng", "6", "640 Kb/s"), dd("deu", "6", "640 Kb/s")]);
    let left_out = no_commentaries(german);
    assert_eq!(reference(&title, &wanted_languages(None), &AudioFacts::default(), &left_out), Some(1));
    // A dub is filed unasked, and a lone commentary is not.
    let suspected = Verdict::CommentaryCrossLanguage;
    for (verdict, answers, reviews) in [
        (Verdict::Keep, &left_out, vec![]),
        (Verdict::Keep, &chosen(german), vec![]),
        (suspected, &left_out, vec![ReviewReason::NoWantedAudio, ReviewReason::CommentaryDetected]),
        (suspected, &chosen(german), vec![ReviewReason::NoWantedAudio]),
        (Verdict::ReferenceUnclear, &chosen(german), vec![ReviewReason::AudioReferenceUnclear]),
    ] {
        let decision = decide_chosen(&title, None, &measured(&[(2, verdict)], 1), answers);
        assert_eq!((decision.reference, order_of(&decision)), (Some(1), vec![2]));
        assert_eq!(decision.reviews, reviews, "{verdict:?}");
    }
    // The first one on the disc and not the best one; never a marked one, one without a language or a dropped one. The
    // user's "keep" does not move it.
    let title = title_of(&[
        video(),
        dd("deu", "6", "640 Kb/s"),
        flagged("1"),
        dd("", "6", "640 Kb/s"),
        dd("fra", "2", "192 Kb/s"),
        truehd("eng", "8"),
    ]);
    let reference_with = |languages: SoundLanguages, word: Option<(u32, AudioOverride)>| {
        let answers = chosen(|answers| answers.sound_languages = languages);
        let reviewed: BTreeMap<u32, AudioOverride> = word.into_iter().collect();
        let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
        let decision = decide_chosen(&title, None, &facts, &answers);
        assert_eq!(reference(&title, &wanted_languages(None), &facts, &answers), decision.reference);
        decision.reference
    };
    let kept = AudioOverride::Keep { order: None, default: false };
    assert_eq!(reference_with(list(&["deu"]), None), Some(4));
    assert_eq!(reference_with(list(&["deu"]), Some((4, kept))), Some(4));
    assert_eq!(reference_with(list(&["deu"]), Some((4, AudioOverride::Drop))), Some(5));
    // Without such a track the first chosen one, as with a list that names the film's own language, or every one.
    assert_eq!(reference_with(list(&["deu", "fra", "eng"]), None), Some(1));
    assert_eq!(reference_with(list(&["own", "deu"]), None), Some(1));
    assert_eq!(reference_with(SoundLanguages::Every, None), Some(1));
    assert_eq!(reference_with(list(&["own"]), None), None);
}

#[test]
fn one_for_each_language_keeps_the_one_that_plays_first() {
    let first = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&verdict_title(), Some("en"), &AudioFacts::default(), &first);
    assert_eq!(order_of(&decision), vec![1]);
    assert_eq!(decision.dropped, vec![(2, AudioDrop::NotFirst), (3, AudioDrop::NotFirst)]);
    assert_eq!(decision.reviews, Vec::new());
    assert_eq!(decision.notes, Vec::new());
    let title = title_of(&[
        video(),
        dd("spa", "2", "192 Kb/s"),
        truehd("eng", "8"),
        dd("spa", "6", "640 Kb/s"),
        dd("eng", "6", "640 Kb/s"),
    ]);
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &first);
    assert_eq!(order_of(&decision), vec![2, 3]);
    assert_eq!(decision.dropped, vec![(1, AudioDrop::NotFirst), (4, AudioDrop::NotFirst)]);
    assert_eq!(defaults(&decision), vec![true, false]);
}

#[test]
fn one_for_each_language_leaves_special_and_nameless_tracks_alone() {
    let nameless = || dd("", "2", "192 Kb/s");
    let title =
        title_of(&[video(), truehd("eng", "8"), flagged("1"), nameless(), dd("eng", "6", "640 Kb/s"), nameless()]);
    let first = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &first);
    assert_eq!(order_of(&decision), vec![1, 3, 5, 2]);
    assert_eq!(kinds(&decision), vec![None, None, None, Some(SoundKind::Commentary)]);
    assert_eq!(decision.dropped, vec![(4, AudioDrop::NotFirst)]);
}

#[test]
fn a_suspected_track_is_not_the_first_one() {
    let title =
        title_of(&[video(), dd("spa", "6", "640 Kb/s"), dts_hd_ma("eng", "6"), dd("eng", "6", "640 Kb/s")]);
    let facts = measured(&[(2, Verdict::Commentary), (3, Verdict::Keep)], 1);
    let left_out = no_commentaries(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&title, Some("es"), &facts, &left_out);
    assert_eq!(order_of(&decision), vec![1, 3]);
    assert_eq!(decision.dropped, vec![(2, AudioDrop::NotFirst)]);
    assert_eq!(decision.reviews, Vec::new());
    let kept = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&title, Some("es"), &facts, &kept);
    assert_eq!(order_of(&decision), vec![1, 3, 2]);
    assert_eq!(kinds(&decision), vec![None, None, None]);
    assert_eq!(decision.reviews, Vec::new());
    assert_eq!(noted(&decision), vec![(Note::PossibleCommentary, Some(2))]);
    // A verdict that does not count suspects nothing: the higher ranked track is the first one again.
    let unmeasured = AudioFacts { veto_holds: true, ..facts };
    assert_eq!(order_of(&decide_chosen(&title, Some("es"), &unmeasured, &left_out)), vec![1, 2]);
}

#[test]
fn the_track_that_first_would_pick_plays_first() {
    let title =
        title_of(&[video(), dd("spa", "6", "640 Kb/s"), dts_hd_ma("eng", "6"), dd("eng", "6", "640 Kb/s")]);
    let facts = measured(&[(2, Verdict::Commentary), (3, Verdict::Keep)], 1);
    let english = |tracks| {
        chosen(|answers| {
            answers.sound_tracks = tracks;
            answers.first_language = Language::Code("eng".to_string());
        })
    };
    for tracks in [SoundTracks::Every, SoundTracks::First] {
        let decision = decide_chosen(&title, Some("es"), &facts, &english(tracks));
        assert_eq!(order_of(&decision), vec![3, 2, 1]);
        assert_eq!(defaults(&decision), vec![true, false, false]);
        assert_eq!(decision.dropped, Vec::new());
        assert_eq!(decision.reviews, Vec::new());
        // The user's own place and the user's own default win.
        for (order, default, expected) in [(0, false, (vec![2, 3, 1], 0)), (1, true, (vec![3, 2, 1], 1))] {
            let reviewed = BTreeMap::from([(2, AudioOverride::Keep { order: Some(order), default })]);
            let facts = AudioFacts { reviewed: Some(&reviewed), ..facts.clone() };
            let decision = decide_chosen(&title, Some("es"), &facts, &english(tracks));
            assert_eq!((order_of(&decision), defaults(&decision).iter().position(|flag| *flag).unwrap()), expected);
        }
    }
    // A verdict that does not count moves nothing.
    let vetoed = AudioFacts { veto_holds: true, ..facts };
    let decision = decide_chosen(&title, Some("es"), &vetoed, &english(SoundTracks::Every));
    assert_eq!(order_of(&decision), vec![2, 3, 1]);
}

#[test]
fn a_suspected_track_does_not_play_first_in_the_file() {
    let english_first = |languages: &[&str], tracks| {
        chosen(|answers| {
            answers.sound_languages = list(languages);
            answers.first_language = Language::Code("eng".to_string());
            answers.sound_tracks = tracks;
        })
    };
    let played = |title: &Title, facts: &AudioFacts<'_>, answers: &Answers| {
        let decision = decide_chosen(title, Some("es"), facts, answers);
        assert_eq!(decision.reference, Some(1));
        let first = decision.kept.iter().find(|track| track.default).map(|track| track.stream);
        (order_of(&decision), first)
    };
    let stereo = |language| dd(language, "2", "192 Kb/s");
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), stereo("eng")]);
    for tracks in [SoundTracks::First, SoundTracks::Every] {
        let answers = english_first(&["own", "eng"], tracks);
        for (verdict, expected) in [
            (Verdict::Commentary, (vec![1, 2], Some(1))),
            (Verdict::CommentaryCrossLanguage, (vec![1, 2], Some(1))),
            // One that is only noted stays: a note is no reason to go against the first language the user chose.
            (Verdict::NoteCommentary, (vec![2, 1], Some(2))),
            (Verdict::NoteAd, (vec![2, 1], Some(2))),
            (Verdict::Keep, (vec![2, 1], Some(2))),
        ] {
            assert_eq!(played(&title, &measured(&[(2, verdict)], 1), &answers), expected, "{verdict:?}");
        }
        // A verdict that does not count moves nothing.
        let suspected = measured(&[(2, Verdict::CommentaryCrossLanguage)], 1);
        let vetoed = AudioFacts { veto_holds: true, ..suspected.clone() };
        assert_eq!(played(&title, &vetoed, &answers), (vec![2, 1], Some(2)));
        // The user's own place and the user's own default win.
        for (order, default, expected) in [
            (0, false, (vec![2, 1], Some(2))),
            (1, true, (vec![1, 2], Some(2))),
            (1, false, (vec![1, 2], Some(1))),
        ] {
            let reviewed = BTreeMap::from([(2, AudioOverride::Keep { order: Some(order), default })]);
            let facts = AudioFacts { reviewed: Some(&reviewed), ..suspected.clone() };
            assert_eq!(played(&title, &facts, &answers), expected, "{order} {default}");
        }
        // Without a clear track nothing moves.
        let doubted = title_of(&[video(), dd("spa", "6", "640 Kb/s"), stereo("deu"), stereo("eng")]);
        let facts = measured(&[(2, Verdict::Commentary), (3, Verdict::Commentary)], 1);
        assert_eq!(played(&doubted, &facts, &english_first(&["eng", "deu"], tracks)), (vec![3, 2], Some(3)));
        // A track that only the user's "keep" makes the film's own sound is no clear one either.
        let german = with(stereo("deu"), 22, "1");
        let added = title_of(&[video(), dd("spa", "6", "640 Kb/s"), german, stereo("eng")]);
        let mut answers = english_first(&["deu", "eng", "own"], tracks);
        answers.first_language = Language::Code("deu".to_string());
        let reviewed = keep(2, 1);
        let facts = AudioFacts { reviewed: Some(&reviewed), ..measured(&[(3, Verdict::Commentary)], 1) };
        assert_eq!(played(&added, &facts, &answers), (vec![1, 2, 3], Some(1)));
    }
    // The first clear track goes to the front, and the others keep their order.
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), stereo("eng"), stereo("eng"), stereo("spa")]);
    let facts = measured(&[(2, Verdict::Commentary), (3, Verdict::Commentary), (4, Verdict::Keep)], 1);
    let every = english_first(&["own", "eng"], SoundTracks::Every);
    assert_eq!(played(&title, &facts, &every), (vec![1, 2, 3, 4], Some(1)));
}

#[test]
fn a_lossless_track_is_the_better_one_only_when_nothing_speaks_against_it() {
    let title = |second: Attrs| title_of(&[video(), dd("spa", "6", "640 Kb/s"), second, dd("eng", "6", "640 Kb/s")]);
    let (open, marked) = (title(dts_hd_ma("eng", "2")), title(with(dts_hd_ma("eng", "2"), 22, "1")));
    let speakers = no_commentaries(|_| {});
    let quality = chosen(|answers| answers.first_track = FirstTrack::Quality);
    let better = vec![(Note::LosslessOriginalAvailable, None), (Note::LossyBeforeLossless, Some(3))];
    let decision = decide_chosen(&open, Some("es"), &measured(&[(2, Verdict::Keep)], 1), &everything());
    assert_eq!((order_of(&decision), noted(&decision)), (vec![1, 3, 2], better));
    for (verdict, note) in [
        (Verdict::Commentary, Note::PossibleCommentary),
        (Verdict::NoteAd, Note::PossibleAudioDescription),
    ] {
        for answers in [&everything(), &quality] {
            let decision = decide_chosen(&open, Some("es"), &measured(&[(2, verdict)], 1), answers);
            assert_eq!((order_of(&decision), noted(&decision)), (vec![1, 3, 2], vec![(note, Some(2))]));
        }
    }
    // Nor for one that the user added, or kept though the measure suspects it.
    let reviewed = keep(2, 2);
    for (title, facts) in [(&marked, AudioFacts::default()), (&open, measured(&[(2, Verdict::Commentary)], 1))] {
        let facts = AudioFacts { reviewed: Some(&reviewed), ..facts };
        let decision = decide_chosen(title, Some("es"), &facts, &speakers);
        assert_eq!((order_of(&decision), noted(&decision)), (vec![1, 3, 2], Vec::new()));
    }
}

#[test]
fn a_verdict_on_a_track_without_a_language_says_nothing() {
    let title = title_of(&[video(), truehd("eng", "8"), dd("", "6", "640 Kb/s"), truehd("", "2")]);
    let first = no_commentaries(|answers| answers.sound_tracks = SoundTracks::First);
    let unmeasured = decide_chosen(&title, Some("en"), &AudioFacts::default(), &first);
    assert_eq!(order_of(&unmeasured), vec![1, 2, 3]);
    let better = vec![(Note::LosslessOriginalAvailable, None), (Note::LossyBeforeLossless, Some(2))];
    assert_eq!(noted(&unmeasured), better);
    assert_eq!(unmeasured.reviews, Vec::new());
    for verdict in [Verdict::Commentary, Verdict::NoteCommentary, Verdict::AdPattern, Verdict::ReferenceUnclear] {
        let facts = measured(&[(2, verdict), (3, verdict)], 1);
        let vetoed = AudioFacts { veto_holds: true, ..facts.clone() };
        let other = AudioFacts { verdict_reference: Some(2), ..facts.clone() };
        for facts in [facts, vetoed, other] {
            let decision = decide_chosen(&title, Some("en"), &facts, &first);
            assert_eq!(decision.kept, unmeasured.kept, "{facts:?}");
            assert_eq!(decision.notes, unmeasured.notes, "{facts:?}");
            assert_eq!(decision.reviews, Vec::new(), "{facts:?}");
        }
    }
}

#[test]
fn a_noted_track_is_the_first_one_only_when_the_others_are_no_better() {
    let title =
        title_of(&[video(), truehd("spa", "8"), dd("eng", "6", "640 Kb/s"), dd("eng", "2", "224 Kb/s")]);
    let first = |edit: fn(&mut Answers)| {
        no_commentaries(|answers| {
            answers.sound_tracks = SoundTracks::First;
            edit(answers);
        })
    };
    let no_blind = first(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    let blind = first(|_| {});
    for (verdict, answers, order) in [
        (Verdict::AdPattern, &no_blind, vec![1, 3]),
        (Verdict::NoteAd, &no_blind, vec![1, 3]),
        // Kept beside the first one, for its kind is kept.
        (Verdict::NoteAd, &blind, vec![1, 3, 2]),
        (Verdict::NoteCommentary, &blind, vec![1, 3]),
        (Verdict::Keep, &blind, vec![1, 2]),
    ] {
        let decision = decide_chosen(&title, Some("es"), &measured(&[(2, verdict)], 1), answers);
        assert_eq!(order_of(&decision), order, "{verdict:?}");
        assert_eq!(decision.reviews, Vec::new(), "{verdict:?}");
        // Without a better one it is the first one, before one that is suspected.
        let facts = measured(&[(2, Verdict::Commentary), (3, verdict)], 1);
        let decision = decide_chosen(&title, Some("es"), &facts, answers);
        assert_eq!(order_of(&decision), vec![1, 3], "{verdict:?}");
    }
    // With both suspected the first of them is kept, and asked about.
    let facts = measured(&[(2, Verdict::Commentary), (3, Verdict::Commentary)], 1);
    let decision = decide_chosen(&title, Some("es"), &facts, &blind);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.reviews, vec![ReviewReason::CommentaryDetected]);
}

#[test]
fn a_suspected_track_that_is_alone_in_its_language_is_asked_about() {
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dts_hd_ma("eng", "6")]);
    let facts = measured(&[(2, Verdict::Commentary)], 1);
    let left_out = no_commentaries(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&title, Some("es"), &facts, &left_out);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.reviews, vec![ReviewReason::CommentaryDetected]);
    let kept = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&title, Some("es"), &facts, &kept);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.reviews, Vec::new());
    let on_two: Vec<&Noted> = decision.notes.iter().filter(|noted| noted.stream == Some(2)).collect();
    assert_eq!(on_two.len(), 1, "{:?}", decision.notes);
    assert_eq!(on_two[0].note, Note::PossibleCommentary);
    assert_eq!(on_two[0].detail, "the content rule found the commentary pattern on stream 2 (commentary)");
}

#[test]
fn what_the_measure_found_is_said_in_place_of_step_6_s_guess() {
    // Step 6 notes stream 3 for its format alone; the content rule heard more.
    let facts = measured(&[(3, Verdict::CommentaryCrossLanguage)], 1);
    let decision = decide_chosen(&verdict_title(), Some("en"), &facts, &everything());
    let detail = "the content rule found the commentary pattern on stream 3 (commentary-cross-language)".to_string();
    assert_eq!(decision.notes, vec![Noted { note: Note::PossibleCommentary, stream: Some(3), detail }]);
    assert_eq!(decision.reviews, Vec::new());
}

#[test]
fn a_lone_commentary_is_not_filed_as_the_film_s_sound() {
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("eng", "2", "192 Kb/s")]);
    let facts = measured(&[(2, Verdict::CommentaryCrossLanguage)], 1);
    let left_out = no_commentaries(|answers| answers.sound_languages = list(&["eng"]));
    let decision = decide_chosen(&title, Some("es"), &facts, &left_out);
    assert_eq!(order_of(&decision), vec![2]);
    assert_eq!(decision.reviews, vec![ReviewReason::NoWantedAudio, ReviewReason::CommentaryDetected]);
    let kept = chosen(|answers| answers.sound_languages = list(&["eng"]));
    let decision = decide_chosen(&title, Some("es"), &facts, &kept);
    assert_eq!(order_of(&decision), vec![2]);
    assert_eq!(decision.reviews, vec![ReviewReason::NoWantedAudio]);
    // A dub is the film's sound.
    let dub = measured(&[(2, Verdict::Keep)], 1);
    assert_eq!(decide_chosen(&title, Some("es"), &dub, &left_out).reviews, Vec::new());
}

/// KP3-R13: the track that commentary_detected is about, for the review sheet.
#[test]
fn the_suspected_track_is_the_one_in_doubt() {
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("eng", "2", "192 Kb/s")]);
    let facts = measured(&[(2, Verdict::CommentaryCrossLanguage)], 1);
    let left_out = no_commentaries(|answers| answers.sound_languages = list(&["eng"]));
    let decision = decide_chosen(&title, Some("es"), &facts, &left_out);
    assert_eq!(decision.in_doubt, [2]);
    assert_eq!(serde_json::to_value(&decision).unwrap()["in_doubt"], json!([2]));
    // A dub is not suspected, a kept commentary is not asked about, and the rules from before ask of no track.
    let dub = measured(&[(2, Verdict::Keep)], 1);
    for (facts, answers) in [(&dub, left_out), (&facts, everything()), (&facts, today())] {
        let decision = decide_chosen(&title, Some("es"), facts, &answers);
        assert_eq!(decision.in_doubt, [0; 0], "{answers:?}");
        assert_eq!(serde_json::to_value(&decision).unwrap().get("in_doubt"), None);
    }
    // Before the choices the same verdict raises the reason all the same.
    let both = title_of(&[video(), dd("eng", "6", "640 Kb/s"), dd("eng", "2", "192 Kb/s")]);
    let facts = measured(&[(2, Verdict::Commentary)], 1);
    let decision = decide_chosen(&both, Some("en"), &facts, &today());
    assert_eq!((decision.reviews, decision.in_doubt), (vec![ReviewReason::CommentaryDetected], vec![]));
    // Two suspected tracks, in scan order; one that the user kept is settled.
    let three = title_of(&[
        video(),
        dd("eng", "6", "640 Kb/s"),
        dd("eng", "2", "192 Kb/s"),
        dd("eng", "2", "192 Kb/s"),
        dd("eng", "2", "192 Kb/s"),
    ]);
    let suspected = [(4, Verdict::Commentary), (2, Verdict::Commentary), (3, Verdict::Commentary)];
    let kept = keep(3, 1);
    let facts = AudioFacts { reviewed: Some(&kept), ..measured(&suspected, 1) };
    let decision = decide_chosen(&three, Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!(decision.reviews, vec![ReviewReason::CommentaryDetected]);
    assert_eq!(decision.in_doubt, [2, 4]);
}

#[test]
fn a_keeper_of_everything_is_asked_nothing_about_measures() {
    let unclear = measured(&[(2, Verdict::ReferenceUnclear), (3, Verdict::Keep)], 1);
    let vetoed = AudioFacts { veto_holds: true, ..measured(&[(2, Verdict::Commentary)], 1) };
    let other = measured(&[(1, Verdict::Keep), (3, Verdict::Commentary)], 2);
    for facts in [unclear, vetoed, other] {
        let decision = decide_chosen(&verdict_title(), Some("en"), &facts, &everything());
        assert_eq!(order_of(&decision), vec![1, 2, 3]);
        assert_eq!(decision.reviews, Vec::new(), "{facts:?}");
        // Who leaves commentaries out is asked, as today.
        let decision = decide_chosen(&verdict_title(), Some("en"), &facts, &no_commentaries(|_| {}));
        assert_eq!(decision.reviews, vec![ReviewReason::AudioReferenceUnclear], "{facts:?}");
    }
}

#[test]
fn an_unknown_own_language_adds_nothing_and_the_job_asks() {
    let title = title_of(&[video(), dd("eng", "6", "640 Kb/s")]);
    let answers = chosen(|answers| answers.sound_languages = list(&["own"]));
    let decision = decide_chosen(&title, None, &AudioFacts::default(), &answers);
    assert_eq!(decision.kept, Vec::new());
    assert_eq!(decision.dropped, vec![(1, AudioDrop::UnwantedLanguage)]);
    assert_eq!(decision.reviews, vec![ReviewReason::NoWantedAudio]);
}

#[test]
fn an_english_film_with_only_a_german_track_misses_its_language() {
    let german = || dd("deu", "6", "640 Kb/s");
    let reviews = |title: &Title, languages: &[&str], original| {
        let answers = chosen(|answers| answers.sound_languages = list(languages));
        decide_chosen(title, Some(original), &AudioFacts::default(), &answers).reviews
    };
    let alone = title_of(&[video(), german()]);
    assert_eq!(reviews(&alone, &["own", "deu"], "en"), vec![ReviewReason::OriginalLanguageMissing]);
    let beside = title_of(&[video(), german(), dd("", "2", "192 Kb/s")]);
    assert_eq!(reviews(&beside, &["own", "deu"], "en"), Vec::new());
    // Nothing kept: `no_wanted_audio` says it. Not chosen: nothing is missed.
    assert_eq!(reviews(&alone, &["own"], "en"), vec![ReviewReason::NoWantedAudio]);
    assert_eq!(reviews(&alone, &["deu"], "en"), Vec::new());
    // For another film a track without a language is not enough, as today.
    assert_eq!(reviews(&beside, &["own", "deu"], "es"), vec![ReviewReason::OriginalLanguageMissing]);
    assert_eq!(reviews(&beside, &["deu"], "es"), Vec::new());
}

#[test]
fn a_nameless_track_is_not_enough_when_sound_was_left_out_for_its_language() {
    let nameless = || dd("", "2", "192 Kb/s");
    let own = chosen(|answers| answers.sound_languages = list(&["own"]));
    let reviews = |title: &Title| decide_chosen(title, Some("en"), &AudioFacts::default(), &own).reviews;
    let french = title_of(&[video(), dd("fra", "6", "640 Kb/s"), nameless()]);
    assert_eq!(reviews(&french), vec![ReviewReason::NoWantedAudio]);
    // Nor when the two are the same track, whichever of them stands first on the disc.
    let once = chosen(|answers| {
        answers.sound_languages = list(&["own"]);
        answers.same_track_twice = KeepOrLeave::LeaveOut;
    });
    let same = |stream| (stream, "cccc0000000000000000000000000003".to_string());
    let facts = AudioFacts { md5: BTreeMap::from([same(1), same(2)]), ..AudioFacts::default() };
    let twin = || dd("fra", "2", "192 Kb/s");
    for (streams, dropped) in [
        ([video(), twin(), nameless()], (1, AudioDrop::UnwantedLanguage)),
        ([video(), nameless(), twin()], (2, AudioDrop::Duplicate { of: 1 })),
    ] {
        let decision = decide_chosen(&title_of(&streams), Some("en"), &facts, &once);
        assert_eq!(decision.dropped, vec![dropped]);
        assert_eq!(decision.reviews, vec![ReviewReason::NoWantedAudio]);
    }
    // A commentary that was left out for its language is no sound of the film.
    let commentary = title_of(&[video(), with(dd("fra", "2", "192 Kb/s"), 22, "1"), nameless()]);
    assert_eq!(reviews(&commentary), Vec::new());
}

#[test]
fn a_track_the_user_kept_stays_beside_the_first_one() {
    let first = no_commentaries(|answers| answers.sound_tracks = SoundTracks::First);
    let quality = chosen(|answers| {
        answers.sound_tracks = SoundTracks::First;
        answers.first_track = FirstTrack::Quality;
    });
    let marked = title_of(&[video(), truehd("eng", "8"), flagged("1"), dd("eng", "6", "640 Kb/s")]);
    let reviewed = keep(2, 1);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
    let decision = decide_chosen(&marked, Some("en"), &facts, &first);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.dropped, vec![(3, AudioDrop::NotFirst)]);
    // The user's word adds a track and takes no other one's place: not by its order, not by its rank.
    let reviewed = keep(2, 0);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
    assert_eq!(order_of(&decide_chosen(&marked, Some("en"), &facts, &first)), vec![2, 1]);
    let better = title_of(&[video(), dd("eng", "6", "640 Kb/s"), with(truehd("eng", "2"), 22, "1")]);
    for answers in [&first, &quality] {
        let decision = decide_chosen(&better, Some("en"), &facts, answers);
        assert_eq!(order_of(&decision), vec![2, 1]);
        assert_eq!(decision.dropped, Vec::new());
    }
    // Nor does one that the measure suspects.
    let suspected =
        title_of(&[video(), dd("spa", "6", "640 Kb/s"), dts_hd_ma("eng", "6"), dd("eng", "6", "640 Kb/s")]);
    let reviewed = keep(2, 1);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..measured(&[(2, Verdict::Commentary)], 1) };
    let decision = decide_chosen(&suspected, Some("es"), &facts, &first);
    assert_eq!(order_of(&decision), vec![1, 2, 3]);
    assert_eq!(decision.reviews, Vec::new());
    // An unmarked track that is suspected stays the first one beside a marked one the user kept, and is asked about.
    let suspected = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dts_hd_ma("eng", "6"), flagged("1")]);
    let reviewed = keep(3, 2);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..measured(&[(2, Verdict::Commentary)], 1) };
    let decision = decide_chosen(&suspected, Some("es"), &facts, &first);
    assert_eq!(order_of(&decision), vec![1, 2, 3]);
    assert_eq!(decision.reviews, vec![ReviewReason::CommentaryDetected]);
    // The user's word on the first one itself changes nothing.
    let reviewed = keep(1, 0);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..AudioFacts::default() };
    assert_eq!(order_of(&decide_chosen(&verdict_title(), Some("en"), &facts, &first)), vec![1]);
}

#[test]
fn a_track_the_user_kept_is_not_asked_about_again() {
    let title = verdict_title();
    let action = AudioOverride::Keep { order: Some(2), default: false };
    let entries = vec![AudioOverrideEntry { signature: signature(&title.streams, 3), action, by: None }];
    let facts = measured(&[(2, Verdict::Keep), (3, Verdict::Commentary)], 1);
    let answers = no_commentaries(|_| {});
    let asked = decide_chosen(&title, Some("en"), &facts, &answers);
    assert_eq!(asked.reviews, vec![ReviewReason::CommentaryDetected]);
    let facts = AudioFacts { remembered: Some(entries.as_slice()), ..facts };
    let decision = decide_chosen(&title, Some("en"), &facts, &answers);
    assert_eq!(order_of(&decision), vec![1, 2, 3]);
    assert_eq!(decision.reviews, Vec::new());
    // Nor for a doubt about the reference, whose causes count beside a verdict on another track alone.
    for (verdict, against, veto_holds) in
        [(Verdict::ReferenceUnclear, 1, false), (Verdict::ReferenceUnclear, 1, true), (Verdict::Keep, 2, false)]
    {
        let on = |streams: &[u32]| AudioFacts {
            verdicts: streams.iter().map(|stream| (*stream, verdict)).collect(),
            verdict_reference: Some(against),
            veto_holds,
            ..facts.clone()
        };
        let decision = decide_chosen(&title, Some("en"), &on(&[3]), &answers);
        assert_eq!(decision.reviews, Vec::new(), "{verdict:?} {against} {veto_holds}");
        let both = on(&[2, 3]);
        let decision = decide_chosen(&title, Some("en"), &both, &answers);
        assert_eq!(decision.reviews, vec![ReviewReason::AudioReferenceUnclear], "{both:?}");
    }
    // The only track has no language, on the disc or once the French one is left out.
    let own = no_commentaries(|answers| answers.sound_languages = list(&["own"]));
    let nameless = || dd("", "6", "640 Kb/s");
    let kept = keep(1, 0);
    let facts = AudioFacts { reviewed: Some(&kept), ..AudioFacts::default() };
    for title in [title_of(&[video(), nameless()]), title_of(&[video(), nameless(), dd("fra", "6", "640 Kb/s")])] {
        let decision = decide_chosen(&title, Some("en"), &facts, &own);
        assert_eq!(order_of(&decision), vec![1]);
        assert_eq!(decision.reviews, Vec::new());
    }
}

#[test]
fn a_kept_description_with_a_commentary_s_verdict_is_not_asked_about() {
    let title = title_of(&[video(), truehd("eng", "8"), flagged("4")]);
    let facts = measured(&[(2, Verdict::Commentary)], 1);
    let decision = decide_chosen(&title, Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::AudioDescription)]);
    assert_eq!(decision.reviews, Vec::new());
    assert_eq!(decision.notes, Vec::new());
}

#[test]
fn a_measure_of_marked_tracks_alone_asks_nothing() {
    let title = |third: Attrs| {
        title_of(&[video(), truehd("eng", "8"), with(dd("eng", "6", "640 Kb/s"), 22, "1"), third])
    };
    let stereo = || dd("eng", "2", "224 Kb/s");
    let (marked, open) = (title(with(stereo(), 22, "1")), title(stereo()));
    let vetoed = AudioFacts { veto_holds: true, ..measured(&[(2, Verdict::Keep), (3, Verdict::Keep)], 1) };
    let unclear = measured(&[(2, Verdict::ReferenceUnclear), (3, Verdict::ReferenceUnclear)], 1);
    let other = measured(&[(3, Verdict::Keep)], 2);
    let first = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    for facts in [vetoed, unclear, other] {
        let decision = decide_chosen(&marked, Some("en"), &facts, &first);
        assert_eq!(order_of(&decision), vec![1, 2, 3]);
        assert_eq!(decision.reviews, Vec::new(), "{facts:?}");
        let decision = decide_chosen(&open, Some("en"), &facts, &first);
        assert_eq!(decision.dropped, vec![(3, AudioDrop::NotFirst)]);
        assert_eq!(decision.reviews, vec![ReviewReason::AudioReferenceUnclear], "{facts:?}");
    }
}

#[test]
fn a_reference_in_a_language_left_out_still_has_to_be_clear() {
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("deu", "6", "640 Kb/s")]);
    let facts = measured(&[(2, Verdict::ReferenceUnclear)], 1);
    let with_languages = |languages: &[&str]| {
        let answers = chosen(|answers| answers.sound_languages = list(languages));
        decide_chosen(&title, Some("es"), &facts, &answers).reviews
    };
    assert_eq!(with_languages(&["deu"]), vec![ReviewReason::AudioReferenceUnclear]);
    assert_eq!(with_languages(&["own", "deu"]), Vec::new());
}

#[test]
fn no_english_is_noted_only_when_english_was_chosen() {
    let spanish = || dd("spa", "6", "640 Kb/s");
    let notes = |title: &Title, languages: &[&str], facts: &AudioFacts<'_>| {
        let answers = chosen(|answers| answers.sound_languages = list(languages));
        noted(&decide_chosen(title, Some("es"), facts, &answers))
    };
    let none = AudioFacts::default();
    let missing = (Note::NoEnglishAudio, None);
    let alone = title_of(&[video(), spanish()]);
    assert_eq!(notes(&alone, &["own"], &none), Vec::new());
    assert_eq!(notes(&alone, &["own", "eng"], &none), vec![missing]);
    let own_and_english = chosen(|answers| answers.sound_languages = list(&["own", "eng"]));
    for (answers, words) in [
        (own_and_english, "none of the film's own sound that is kept is in English"),
        (today(), "no English audio stream is kept; the original-language audio is"),
    ] {
        assert_eq!(decide_chosen(&alone, Some("es"), &none, &answers).notes[0].detail, words);
    }
    // A commentary is no English sound, whether a mark names it or the measure suspects it.
    let marked = title_of(&[video(), spanish(), flagged("1")]);
    assert_eq!(notes(&marked, &["own", "eng"], &none), vec![missing]);
    let unmarked = title_of(&[video(), spanish(), dd("eng", "2", "192 Kb/s")]);
    assert_eq!(notes(&unmarked, &["own", "eng"], &none), Vec::new());
    let suspected = measured(&[(2, Verdict::Commentary)], 1);
    let both = vec![missing, (Note::PossibleCommentary, Some(2))];
    assert_eq!(notes(&unmarked, &["own", "eng"], &suspected), both);
}

#[test]
fn the_menu_is_judged_against_the_reference_of_the_title() {
    // The Spanish reference is left out, so the menu may drop the higher ranked German track, and the pick comes after.
    let title =
        title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("deu", "6", "640 Kb/s"), dd("deu", "6", "448 Kb/s")]);
    let menu = BTreeMap::from([(2, confirmed(AudioRole::Commentary, &["c010"], &["AUDIO: Commentary"]))]);
    let facts = AudioFacts { menu, ..measured(&[(2, Verdict::ReferenceUnclear), (3, Verdict::Keep)], 1) };
    for tracks in [SoundTracks::Every, SoundTracks::First] {
        let answers = no_commentaries(|answers| {
            answers.sound_languages = list(&["deu"]);
            answers.sound_tracks = tracks;
        });
        let decision = decide_chosen(&title, Some("es"), &facts, &answers);
        assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Dropped)]);
        assert_eq!(order_of(&decision), vec![3]);
        assert_eq!(decision.reference, Some(1));
        // The doubt about the reference outlasts the drop (EO-4).
        assert_eq!(decision.reviews, vec![ReviewReason::AudioReferenceUnclear]);
    }
    // A drop that would move it is not made (MR-4), as in `a_drop_that_would_move_the_reference_is_not_made`.
    let title =
        title_of(&[video(), dd("eng", "1", "192 Kb/s"), dd("eng", "1", "640 Kb/s"), dd("eng", "2", "448 Kb/s")]);
    let menu = BTreeMap::from([(1, confirmed(AudioRole::Commentary, &["c010"], &["AUDIO: Commentary"]))]);
    let facts = AudioFacts { menu, ..AudioFacts::default() };
    let decision = decide_chosen(&title, Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::ReferenceWouldChange)]);
    assert_eq!((decision.reference, order_of(&decision)), (Some(3), vec![3, 2, 1]));
}

#[test]
fn the_menu_marks_a_commentary_that_is_kept() {
    let no_blind = chosen(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    let decision = decide_chosen(&menu_title(), Some("en"), &menu_facts(), &no_blind);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary)]);
    assert_eq!(names(&decision), vec!["TrueHD 7.1", "Commentary (Dolby Digital 2.0)"]);
    assert_eq!((defaults(&decision), originals(&decision)), (vec![true, false], vec![true, false]));
    assert_eq!(decision.dropped, vec![(3, AudioDrop::Menu { role: AudioRole::AudioDescription })]);
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Marked), (3, MenuOutcome::Dropped)]);
    assert_eq!(noted(&decision), vec![(Note::MenuDropped, Some(3))]);
    assert_eq!(decision.reviews, Vec::new());
    let written = serde_json::to_value(&decision).unwrap();
    assert_eq!(written["menu"][0]["outcome"], json!("marked"));
    assert_eq!(serde_json::from_value::<AudioDecision>(written).unwrap(), decision);
    // The measure's word on a marked track says nothing, as on every other track that is not the film's own sound.
    let facts = AudioFacts {
        verdicts: BTreeMap::from([(3, Verdict::Commentary)]),
        verdict_reference: Some(1),
        ..named_by_menu(&[(3, AudioRole::AudioDescription)])
    };
    let decision = decide_chosen(&menu_title(), Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!(kinds(&decision), vec![None, None, Some(SoundKind::AudioDescription)]);
    assert_eq!(decision.reviews, Vec::new());
}

#[test]
fn a_menu_that_disputes_the_reference_marks_nothing() {
    let facts = named_by_menu(&[(1, AudioRole::Commentary), (2, AudioRole::Commentary)]);
    for (answers, reviews) in
        [(everything(), Vec::new()), (no_commentaries(|_| {}), vec![ReviewReason::AudioReferenceUnclear])]
    {
        let decision = decide_chosen(&menu_title(), Some("en"), &facts, &answers);
        assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::Reference), (2, MenuOutcome::ReferenceDisputed)]);
        assert_eq!(order_of(&decision), vec![1, 2, 3]);
        assert_eq!(kinds(&decision), vec![None, None, None]);
        assert_eq!(decision.reviews, reviews);
        assert_eq!(decision.notes.last().map(|noted| (noted.note, noted.stream)), CONFLICT_ON_1);
    }
}

#[test]
fn the_menu_s_word_on_the_reference_s_twin_disputes_it() {
    // The French stream 1 has the packets of the English reference, stream 2. Both stay (KP1-E22).
    let once = |answers: &mut Answers| answers.same_track_twice = KeepOrLeave::LeaveOut;
    let twins = |roles: &[(u32, AudioRole)]| AudioFacts { md5: dubbed_md5(), ..named_by_menu(roles) };
    let twin = [(1, AudioRole::Commentary)];
    let decision = decide_chosen(&dubbed_title(), Some("en"), &twins(&twin), &no_commentaries(once));
    assert_eq!((decision.reference, outcomes(&decision)), (Some(2), vec![(1, MenuOutcome::Reference)]));
    assert_eq!((order_of(&decision), kinds(&decision)), (vec![2, 3, 1], vec![None, None, None]));
    assert_eq!(decision.dropped, Vec::new());
    assert_eq!(decision.reviews, vec![ReviewReason::AudioReferenceUnclear]);
    assert_eq!(noted(&decision).last().copied(), CONFLICT_ON_1);
    // As for a disputed reference the others are refused with it, and nothing is asked where nothing can change.
    let both = twins(&[(1, AudioRole::Commentary), (3, AudioRole::Commentary)]);
    let decision = decide_chosen(&dubbed_title(), Some("en"), &both, &chosen(once));
    assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::Reference), (3, MenuOutcome::ReferenceDisputed)]);
    assert_eq!((order_of(&decision), kinds(&decision)), (vec![2, 3, 1], vec![None, None, None]));
    assert_eq!(decision.reviews, Vec::new());
    // The same where the disc holds only these two.
    let alone = title_of(&[video(), dd("fra", "6", "640 Kb/s"), dd("eng", "6", "640 Kb/s")]);
    let decision = decide_chosen(&alone, Some("en"), &twins(&twin), &no_commentaries(once));
    assert_eq!((order_of(&decision), outcomes(&decision)), (vec![2, 1], vec![(1, MenuOutcome::Reference)]));
    // The user's "keep" outranks the menu here too.
    let reviewed = keep(1, 1);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..twins(&twin) };
    let decision = decide_chosen(&dubbed_title(), Some("en"), &facts, &no_commentaries(once));
    assert_eq!((order_of(&decision), outcomes(&decision)), (vec![2, 1, 3], vec![(1, MenuOutcome::Overridden)]));
    assert_eq!(decision.reviews, Vec::new());
}

#[test]
fn any_word_of_the_user_settles_what_the_menu_says_of_the_reference_s_twin() {
    let title = dubbed_title();
    let says = |roles: &[(u32, AudioRole)]| AudioFacts { md5: dubbed_md5(), ..named_by_menu(roles) };
    let twin = [(1, AudioRole::Commentary)];
    let left_out = no_commentaries(|_| {});
    let asked = decide_chosen(&title, Some("en"), &says(&twin), &left_out);
    assert_eq!(asked.reviews, vec![ReviewReason::AudioReferenceUnclear]);
    let kept = AudioOverride::Keep { order: Some(1), default: false };
    for (word, answers, outcome, order) in [
        (kept.clone(), &left_out, MenuOutcome::Overridden, vec![2, 1, 3]),
        (kept, &everything(), MenuOutcome::Overridden, vec![2, 1, 3]),
        (AudioOverride::Commentary, &everything(), MenuOutcome::Overridden, vec![2, 3, 1]),
        (AudioOverride::Commentary, &left_out, MenuOutcome::NotKept, vec![2, 3]),
        (AudioOverride::Drop, &everything(), MenuOutcome::NotKept, vec![2, 3]),
        (AudioOverride::Drop, &left_out, MenuOutcome::NotKept, vec![2, 3]),
    ] {
        let reviewed = BTreeMap::from([(1, word.clone())]);
        let entries = vec![AudioOverrideEntry { signature: signature(&title.streams, 1), action: word, by: None }];
        for facts in [
            AudioFacts { reviewed: Some(&reviewed), ..says(&twin) },
            AudioFacts { remembered: Some(entries.as_slice()), ..says(&twin) },
        ] {
            let decision = decide_chosen(&title, Some("en"), &facts, answers);
            assert_eq!(outcomes(&decision), vec![(1, outcome)], "{reviewed:?}");
            assert_eq!((order_of(&decision), decision.reference), (order.clone(), Some(2)), "{reviewed:?}");
            assert_eq!(decision.reviews, Vec::new(), "{reviewed:?}");
            assert!(noted(&decision).iter().all(|(note, _)| *note != Note::MenuReferenceConflict), "{reviewed:?}");
        }
    }
    // Nothing disputes the reference any more, so the menu's word on another track is followed.
    let reviewed = BTreeMap::from([(1, AudioOverride::Drop)]);
    let both = says(&[(1, AudioRole::Commentary), (3, AudioRole::Commentary)]);
    let facts = AudioFacts { reviewed: Some(&reviewed), ..both };
    let decision = decide_chosen(&title, Some("en"), &facts, &left_out);
    assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::NotKept), (3, MenuOutcome::Dropped)]);
    assert_eq!((order_of(&decision), decision.reviews), (vec![2], Vec::new()));
}

#[test]
fn the_menu_s_word_on_a_track_with_the_reference_s_packets_is_its_word_on_the_reference() {
    let same = |roles: &[(u32, AudioRole)]| AudioFacts { md5: dubbed_md5(), ..named_by_menu(roles) };
    let unclear = || vec![ReviewReason::AudioReferenceUnclear];
    // The Spanish reference is left out for its language, and German stream 2 is the same track.
    let title =
        title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("deu", "6", "640 Kb/s"), dd("deu", "2", "224 Kb/s")]);
    let german = |answers: &mut Answers| answers.sound_languages = list(&["deu"]);
    for answers in [chosen(german), no_commentaries(german)] {
        let decision = decide_chosen(&title, Some("es"), &same(&[(2, AudioRole::Commentary)]), &answers);
        assert_eq!((decision.reference, outcomes(&decision)), (Some(1), vec![(2, MenuOutcome::Reference)]));
        assert_eq!((order_of(&decision), kinds(&decision)), (vec![2, 3], vec![None, None]));
        assert_eq!(decision.dropped, vec![(1, AudioDrop::UnwantedLanguage)]);
        assert_eq!(decision.reviews, unclear());
        let detail = "the disc's menu calls stream 2, the same track as the programme reference, stream 1, a \
                      commentary (\"AUDIO: Commentary\"); nothing was dropped on the menu's word";
        assert_eq!(decision.notes.last().map(|noted| (noted.stream, noted.detail.as_str())), Some((Some(2), detail)));
    }
    // Both are kept: the English reference, stream 2, and French stream 1.
    let french = same(&[(1, AudioRole::Commentary)]);
    for (answers, reviews) in [(everything(), Vec::new()), (no_commentaries(|_| {}), unclear())] {
        let decision = decide_chosen(&dubbed_title(), Some("en"), &french, &answers);
        assert_eq!((decision.reference, outcomes(&decision)), (Some(2), vec![(1, MenuOutcome::Reference)]));
        assert_eq!((order_of(&decision), kinds(&decision)), (vec![2, 3, 1], vec![None, None, None]));
        assert_eq!((decision.dropped, decision.reviews), (Vec::new(), reviews));
    }
    // The menu may also name the one that is left out as the same track as the kept reference.
    let once = no_commentaries(|answers| answers.same_track_twice = KeepOrLeave::LeaveOut);
    let facts = AudioFacts { md5: twin_md5(), ..named_by_menu(&[(3, AudioRole::Commentary)]) };
    let decision = decide_chosen(&office_title_1(), Some("en"), &facts, &once);
    assert_eq!((decision.reference, outcomes(&decision)), (Some(1), vec![(3, MenuOutcome::Reference)]));
    assert_eq!((order_of(&decision), decision.reviews), (vec![1, 2], unclear()));
    // Without the reference's own checksum nothing is known to be the same track.
    let mut facts = french.clone();
    facts.md5.remove(&2);
    let decision = decide_chosen(&dubbed_title(), Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!((order_of(&decision), outcomes(&decision)), (vec![2, 3], vec![(1, MenuOutcome::Dropped)]));
    // Today a track that is left out is not kept, whatever its packets are.
    let decision = decide_chosen(&dubbed_title(), Some("en"), &french, &today());
    assert_eq!((order_of(&decision), outcomes(&decision)), (vec![2, 3], vec![(1, MenuOutcome::NotKept)]));
    assert_eq!(decision.reviews, Vec::new());
}

#[test]
fn a_refused_word_of_the_menu_is_asked_about_when_a_kind_it_names_is_left_out() {
    let no_blind = chosen(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    let (commentary, blind) = (AudioRole::Commentary, AudioRole::AudioDescription);
    let unclear = || vec![ReviewReason::AudioReferenceUnclear];
    // On the reference (stream 1), on the other candidate, or on both of them.
    for (first, second, reviews) in [
        (blind, blind, unclear()),
        (blind, commentary, unclear()),
        (commentary, blind, unclear()),
        (commentary, commentary, Vec::new()),
    ] {
        let facts = named_by_menu(&[(1, first), (2, second)]);
        let decision = decide_chosen(&menu_title(), Some("en"), &facts, &no_blind);
        assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::Reference), (2, MenuOutcome::ReferenceDisputed)]);
        assert_eq!((order_of(&decision), decision.dropped.len()), (vec![1, 2, 3], 0));
        assert_eq!(decision.reviews, reviews, "{first:?}, {second:?}");
        assert_eq!(decide_chosen(&menu_title(), Some("en"), &facts, &everything()).reviews, Vec::new());
    }
    // A track that is left out anyway asks nothing.
    let title = title_of(&[video(), truehd("eng", "8"), flagged("4")]);
    let decision = decide_chosen(&title, Some("en"), &named_by_menu(&[(1, commentary), (2, blind)]), &no_blind);
    assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::Reference), (2, MenuOutcome::NotKept)]);
    assert_eq!(decision.reviews, Vec::new());
}

#[test]
fn a_marked_track_the_flags_name_too_has_one_kind() {
    let title = title_of(&[video(), truehd("eng", "8"), flagged("1")]);
    let decision = decide_chosen(&title, Some("en"), &named_by_menu(&[(2, AudioRole::Commentary)]), &everything());
    assert_eq!(names(&decision), vec!["TrueHD 7.1", "Commentary (Dolby Digital 2.0)"]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary)]);
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Marked)]);
    assert_eq!((decision.dropped, decision.notes), (Vec::new(), Vec::new()));
}

#[test]
fn a_marked_track_stands_among_the_special_ones_in_the_disc_s_order() {
    let title = title_of(&[video(), truehd("eng", "8"), dd("eng", "2", "192 Kb/s"), flagged("4")]);
    let decision = decide_chosen(&title, Some("en"), &named_by_menu(&[(2, AudioRole::Commentary)]), &everything());
    assert_eq!(order_of(&decision), vec![1, 2, 3]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary), Some(SoundKind::AudioDescription)]);
}

#[test]
fn the_menu_s_word_on_a_track_that_is_special_already_counts_as_on_any_other() {
    let title = |flags| title_of(&[video(), truehd("eng", "8"), flagged(flags)]);
    let no_blind = chosen(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    // Left out for the kind that the menu names, called after the first of its two kinds when both are kept.
    for (flags, role, left_out) in [
        ("1", AudioRole::AudioDescription, &no_blind),
        ("4", AudioRole::Commentary, &no_commentaries(|_| {})),
    ] {
        let facts = named_by_menu(&[(2, role)]);
        let decision = decide_chosen(&title(flags), Some("en"), &facts, left_out);
        assert_eq!(order_of(&decision), vec![1]);
        assert_eq!(decision.dropped, vec![(2, AudioDrop::Menu { role })]);
        assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Dropped)]);
        assert_eq!(noted(&decision), vec![(Note::MenuDropped, Some(2))]);
        assert_eq!(decision.reviews, Vec::new());
        let decision = decide_chosen(&title(flags), Some("en"), &facts, &everything());
        assert_eq!(names(&decision), vec!["TrueHD 7.1", "Commentary (Dolby Digital 2.0)"]);
        assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Marked)]);
    }
    // Step 1 left it out already.
    let facts = named_by_menu(&[(2, AudioRole::AudioDescription)]);
    let decision = decide_chosen(&title("1"), Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!(decision.dropped, vec![(2, AudioDrop::Flagged { flags: 1 })]);
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::NotKept)]);
    // It is refused with the others, and then stays what it was.
    let facts = named_by_menu(&[(1, AudioRole::Commentary), (2, AudioRole::Commentary)]);
    let decision = decide_chosen(&title("4"), Some("en"), &facts, &everything());
    assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::Reference), (2, MenuOutcome::ReferenceDisputed)]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::AudioDescription)]);
    // It is no sound of the film, so without it no less of that is left.
    let german = with(dd("deu", "2", "192 Kb/s"), 22, "1");
    let german = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("deu", "2", "192 Kb/s"), german]);
    let answers = chosen(|answers| {
        answers.sound_languages = list(&["deu"]);
        answers.sound_for_blind = KeepOrLeave::LeaveOut;
    });
    let facts = named_by_menu(&[(2, AudioRole::Commentary), (3, AudioRole::AudioDescription)]);
    let decision = decide_chosen(&german, Some("es"), &facts, &answers);
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Marked), (3, MenuOutcome::Dropped)]);
    assert_eq!(order_of(&decision), vec![2]);
    assert_eq!(decision.reviews, vec![ReviewReason::NoWantedAudio]);
}

#[test]
fn the_user_s_word_commentary_outranks_the_menu_s() {
    let word = BTreeMap::from([(2, AudioOverride::Commentary)]);
    let facts = AudioFacts { reviewed: Some(&word), ..named_by_menu(&[(2, AudioRole::AudioDescription)]) };
    let no_blind = chosen(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    let decision = decide_chosen(&menu_title(), Some("en"), &facts, &no_blind);
    assert_eq!(order_of(&decision), vec![1, 3, 2]);
    assert_eq!(kinds(&decision), vec![None, None, Some(SoundKind::Commentary)]);
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Overridden)]);
    // Left out by that word, it is not kept.
    let decision = decide_chosen(&menu_title(), Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!(decision.dropped, vec![(2, AudioDrop::SaidCommentary)]);
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::NotKept)]);
}

#[test]
fn without_a_reference_the_menu_marks_only_beside_a_known_play_stream() {
    let none = Option::<SoundKind>::None;
    for (menu_play, outcome, kind) in [
        (None, MenuOutcome::NoReference, none),
        (Some(1), MenuOutcome::Marked, Some(SoundKind::Commentary)),
    ] {
        let facts = AudioFacts { menu_play, ..named_by_menu(&[(2, AudioRole::Commentary)]) };
        let decision = decide_chosen(&no_language_title(), Some("en"), &facts, &everything());
        assert_eq!(decision.reference, None);
        assert_eq!(outcomes(&decision), vec![(2, outcome)]);
        assert_eq!((order_of(&decision), kinds(&decision)), (vec![1, 2], vec![none, kind]));
    }
}

#[test]
fn a_mark_that_would_move_the_reference_is_not_made() {
    // The title of `a_drop_that_would_move_the_reference_is_not_made`: without stream 1 the reference would be 2.
    let title =
        title_of(&[video(), dd("eng", "1", "192 Kb/s"), dd("eng", "1", "640 Kb/s"), dd("eng", "2", "448 Kb/s")]);
    let (commentary, blind) = (AudioRole::Commentary, AudioRole::AudioDescription);
    let unclear = vec![ReviewReason::AudioReferenceUnclear];
    let first = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    let no_blind = chosen(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    // Asked only where the reference can change what is kept (KP1-R10), or where the menu's kind is left out (KP1-E17);
    // noted in every case.
    for (role, answers, order, reviews) in [
        (commentary, everything(), vec![3, 2, 1], Vec::new()),
        (commentary, no_commentaries(|_| {}), vec![3, 2, 1], unclear.clone()),
        (commentary, first, vec![3], unclear.clone()),
        (commentary, no_blind.clone(), vec![3, 2, 1], Vec::new()),
        (blind, no_blind, vec![3, 2, 1], unclear),
    ] {
        let facts = named_by_menu(&[(1, role)]);
        let decision = decide_chosen(&title, Some("en"), &facts, &answers);
        assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::ReferenceWouldChange)]);
        assert_eq!((decision.reference, order_of(&decision)), (Some(3), order));
        assert!(kinds(&decision).iter().all(Option::is_none));
        assert_eq!(decision.reviews, reviews);
        let detail = "without the tracks the menu names (stream 1) the audio reference would move from 3 to 2; the \
                      tracks stay as they are";
        let moved = Noted { note: Note::MenuReferenceConflict, stream: None, detail: detail.to_string() };
        assert_eq!(decision.notes.last(), Some(&moved));
    }
}

#[test]
fn a_lone_commentary_by_the_menu_s_word_is_not_filed_as_the_film_s_sound() {
    let german = |answers: &mut Answers| answers.sound_languages = list(&["deu"]);
    let held = vec![ReviewReason::NoWantedAudio];
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("deu", "2", "192 Kb/s")]);
    let facts = named_by_menu(&[(2, AudioRole::Commentary)]);
    let decision = decide_chosen(&title, Some("es"), &facts, &no_commentaries(german));
    assert_eq!((order_of(&decision), kinds(&decision)), (vec![2], vec![None]));
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::WouldLeaveNone)]);
    assert_eq!(decision.reviews, held);
    let decision = decide_chosen(&title, Some("es"), &facts, &chosen(german));
    assert_eq!((order_of(&decision), kinds(&decision)), (vec![2], vec![Some(SoundKind::Commentary)]));
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Marked)]);
    assert_eq!(decision.reviews, held);
    // Where one of two would be left out and the other marked, neither is.
    let stereo = || dd("deu", "2", "192 Kb/s");
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), stereo(), stereo()]);
    let facts = named_by_menu(&[(2, AudioRole::Commentary), (3, AudioRole::AudioDescription)]);
    let decision = decide_chosen(&title, Some("es"), &facts, &no_commentaries(german));
    assert_eq!((order_of(&decision), kinds(&decision)), (vec![2, 3], vec![None, None]));
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::WouldLeaveNone), (3, MenuOutcome::WouldLeaveNone)]);
    assert_eq!((decision.dropped.len(), decision.reviews), (1, held));
}

#[test]
fn the_menu_s_word_on_a_reference_that_is_left_out_is_heard() {
    let german = |answers: &mut Answers| answers.sound_languages = list(&["deu"]);
    let title = title_of(&[video(), dd("spa", "6", "640 Kb/s"), dd("deu", "2", "192 Kb/s")]);
    let facts = named_by_menu(&[(1, AudioRole::Commentary), (2, AudioRole::Commentary)]);
    for answers in [chosen(german), no_commentaries(german)] {
        let decision = decide_chosen(&title, Some("es"), &facts, &answers);
        assert_eq!(outcomes(&decision), vec![(1, MenuOutcome::Reference), (2, MenuOutcome::ReferenceDisputed)]);
        assert_eq!((order_of(&decision), kinds(&decision)), (vec![2], vec![None]));
        assert_eq!(decision.dropped, vec![(1, AudioDrop::UnwantedLanguage)]);
        assert_eq!(decision.reviews, vec![ReviewReason::AudioReferenceUnclear]);
        assert_eq!(decision.notes.last().map(|noted| (noted.note, noted.stream)), CONFLICT_ON_1);
    }
}

#[test]
fn one_for_each_language_is_picked_after_the_menu() {
    let first = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    let commentary = named_by_menu(&[(2, AudioRole::Commentary)]);
    let decision = decide_chosen(&menu_title(), Some("en"), &commentary, &first);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary)]);
    assert_eq!(decision.dropped, vec![(3, AudioDrop::NotFirst)]);
    let title =
        title_of(&[video(), dd("spa", "6", "640 Kb/s"), dts_hd_ma("eng", "6"), dd("eng", "6", "640 Kb/s")]);
    let left_out = no_commentaries(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&title, Some("es"), &commentary, &left_out);
    assert_eq!(order_of(&decision), vec![1, 3]);
    assert_eq!(decision.dropped, vec![(2, AudioDrop::Menu { role: AudioRole::Commentary })]);
    let decision = decide_chosen(&title, Some("es"), &commentary, &first);
    assert_eq!((order_of(&decision), decision.dropped), (vec![1, 3, 2], Vec::new()));
}

#[test]
fn a_simpler_copy_goes_with_the_track_the_menu_drops() {
    let title = office_title_1();
    let menu_drop = (3, AudioDrop::Menu { role: AudioRole::Commentary });
    let commentary = named_by_menu(&[(3, AudioRole::Commentary)]);
    let decision = decide_chosen(&title, Some("en"), &commentary, &no_commentaries(|_| {}));
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.dropped, vec![menu_drop.clone(), (4, AudioDrop::Derived)]);
    // Behind the track that the menu marks it is what its track is (KP1-E23).
    let decision = decide_chosen(&title, Some("en"), &commentary, &everything());
    assert_eq!(order_of(&decision), vec![1, 2, 3, 4]);
    let copy = Some(SoundKind::SimplerCopy);
    let marked = Some(SoundKind::Commentary);
    assert_eq!(kinds(&decision), vec![None, copy, marked, marked]);
    // One that the menu calls a commentary is called so, right behind its own track, which stays.
    let facts = named_by_menu(&[(2, AudioRole::Commentary)]);
    let decision = decide_chosen(&title, Some("en"), &facts, &everything());
    assert_eq!(outcomes(&decision), vec![(2, MenuOutcome::Marked)]);
    assert_eq!(order_of(&decision), vec![1, 2, 3, 4]);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary), None, copy]);
    assert_eq!(names(&decision)[1], "Commentary (DTS 5.1)");
    // It goes with its track all the same.
    let facts = named_by_menu(&[(3, AudioRole::Commentary), (4, AudioRole::AudioDescription)]);
    let decision = decide_chosen(&title, Some("en"), &facts, &no_commentaries(|_| {}));
    assert_eq!(decision.dropped, vec![menu_drop, (4, AudioDrop::Derived)]);
    assert_eq!(outcomes(&decision), vec![(3, MenuOutcome::Dropped), (4, MenuOutcome::NotKept)]);
}

#[test]
fn a_simpler_copy_of_a_track_that_is_not_the_first_goes_with_it() {
    let first = chosen(|answers| answers.sound_tracks = SoundTracks::First);
    let decision = decide_chosen(&office_title_1(), Some("en"), &AudioFacts::default(), &first);
    assert_eq!(order_of(&decision), vec![1, 2]);
    assert_eq!(decision.dropped, vec![(3, AudioDrop::NotFirst), (4, AudioDrop::Derived)]);
}

#[test]
fn the_film_s_sound_is_never_a_copy_of_a_kept_commentary() {
    let stereo = || dd("eng", "2", "192 Kb/s");
    let same = |stream| (stream, "cccc0000000000000000000000000003".to_string());
    let facts = AudioFacts { md5: BTreeMap::from([same(1), same(2)]), ..AudioFacts::default() };
    let once = chosen(|answers| answers.same_track_twice = KeepOrLeave::LeaveOut);
    let decision = decide_chosen(&title_of(&[video(), flagged("1"), stereo()]), Some("en"), &facts, &once);
    assert_eq!(order_of(&decision), vec![2, 1]);
    assert_eq!(decision.dropped, Vec::new());
    let decision = decide_chosen(&title_of(&[video(), stereo(), flagged("1")]), Some("en"), &facts, &once);
    assert_eq!(order_of(&decision), vec![1]);
    assert_eq!(decision.dropped, vec![(2, AudioDrop::Duplicate { of: 1 })]);
}

#[test]
fn special_tracks_stand_in_the_order_of_the_languages() {
    let commentary = |language| with(dd(language, "2", "192 Kb/s"), 22, "1");
    let title =
        title_of(&[video(), commentary(""), commentary("fra"), commentary("eng"), dd("eng", "6", "640 Kb/s")]);
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![4, 3, 2, 1]);
}

#[test]
fn two_copies_of_one_track_stand_behind_it_in_the_disc_s_order() {
    let core = |bitrate| with(dts("eng", "6", bitrate), 22, "2304");
    let title = title_of(&[video(), dts_hd_ma("eng", "6"), core("768 Kb/s"), core("1.5 Mb/s")]);
    let decision = decide_chosen(&title, Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![1, 2, 3]);
}

#[test]
fn the_user_s_word_commentary_outranks_a_description() {
    let title = title_of(&[video(), dd("eng", "6", "640 Kb/s"), dd("eng", "2", "192 Kb/s")]);
    let record = record_of(&[("Surround 5.1", "English"), ("Stereo", "Descriptive Audio")]);
    let word = BTreeMap::from([(2, AudioOverride::Commentary)]);
    let facts = AudioFacts { discdb: Some(&record), reviewed: Some(&word), ..AudioFacts::default() };
    let no_blind = chosen(|answers| answers.sound_for_blind = KeepOrLeave::LeaveOut);
    let decision = decide_chosen(&title, Some("en"), &facts, &no_blind);
    assert_eq!(kinds(&decision), vec![None, Some(SoundKind::Commentary)]);
    assert_eq!(decision.dropped, Vec::new());
}

#[test]
fn each_kind_left_out_alone_takes_only_its_own_tracks() {
    let stereo = || dd("eng", "2", "192 Kb/s");
    let title = title_of(&[
        video(),
        dd("eng", "6", "640 Kb/s"),
        flagged("4"),
        flagged("512"),
        stereo(),
        stereo(),
        flagged("1"),
    ]);
    let record = record_of(&[
        ("Surround 5.1", "English"),
        ("Stereo", ""),
        ("Stereo", ""),
        ("Stereo", "Isolated Score"),
        ("Stereo", "Music and Effects"),
        ("Stereo", ""),
    ]);
    let facts = AudioFacts { discdb: Some(&record), ..AudioFacts::default() };
    let leave_out = KeepOrLeave::LeaveOut;
    let music = [DescriptionKind::IsolatedScore, DescriptionKind::MusicAndEffects];
    let music = music.map(|kind| AudioDrop::Described { kind });
    for (answers, dropped) in [
        (chosen(|answers| answers.commentaries = leave_out), vec![(6, AudioDrop::Flagged { flags: 1 })]),
        (chosen(|answers| answers.sound_for_blind = leave_out), vec![(2, AudioDrop::Flagged { flags: 4 })]),
        (chosen(|answers| answers.music_only = leave_out), vec![(4, music[0].clone()), (5, music[1].clone())]),
        (chosen(|answers| answers.picture_in_picture = leave_out), vec![(3, AudioDrop::Secondary)]),
    ] {
        assert_eq!(decide_chosen(&title, Some("en"), &facts, &answers).dropped, dropped);
    }
}

#[test]
fn the_user_s_keep_makes_a_copy_the_film_s_sound_and_a_moved_track_takes_its_copy_along() {
    let title = office_title_1();
    let decide_with_word = |word: BTreeMap<u32, AudioOverride>| {
        let facts = AudioFacts { reviewed: Some(&word), ..AudioFacts::default() };
        decide_chosen(&title, Some("en"), &facts, &everything())
    };
    let copy = Some(SoundKind::SimplerCopy);
    let decision = decide_with_word(keep(2, 2));
    assert_eq!(order_of(&decision), vec![1, 3, 4, 2]);
    assert_eq!(kinds(&decision), vec![None, None, copy, None]);
    let decision = decide_with_word(keep(3, 0));
    assert_eq!(order_of(&decision), vec![3, 4, 1, 2]);
    assert_eq!(kinds(&decision), vec![None, copy, None, copy]);
}
