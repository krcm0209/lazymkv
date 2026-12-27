//! Tests of the sound rule over the user's answers (the what-to-keep design, parts 5.1, 9.2 and 9.4).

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
    assert_eq!(languages, vec![Some("deu"), Some("fra"), Some("spa")]);
    assert_eq!(defaults(&decision), vec![true, false, false]);
    assert_eq!(originals(&decision), vec![false, false, true]);
    assert_eq!(decision.dropped, Vec::new());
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
    assert_eq!(names(&decision), vec!["DTS-HD MA 5.1", "Commentary (DTS-HD MA 2.0)", "DTS 2.0"]);
    let decision = decide_chosen(&copy_only, Some("en"), &AudioFacts::default(), &no_commentaries);
    assert_eq!(decision.dropped, vec![(1, AudioDrop::Flagged { flags: 1 }), (2, AudioDrop::Derived)]);
    // A copy that is marked too is called what it is (KP1-R7).
    let decision = decide_chosen(&title("2305"), Some("en"), &AudioFacts::default(), &everything());
    assert_eq!(order_of(&decision), vec![3, 1, 2]);
    assert_eq!(names(&decision)[2], "Commentary (DTS 2.0)");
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
    let entries = vec![AudioOverrideEntry { signature: second, action: AudioOverride::Commentary }];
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
    let reviewed = BTreeMap::from([(2, AudioOverride::Keep { order: 1, default: false })]);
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
    let reviewed = BTreeMap::from([(1, AudioOverride::Keep { order: 1, default: false })]);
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
        (2, AudioOverride::Keep { order: 2, default: false }),
        (3, AudioOverride::Keep { order: 1, default: false }),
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
