//! Tests of the facts beside the sentences, and of the list of each title's tracks (the review page's answers, task 4).
//! What a show's sheet alone says is tested in `review_tv`, and how a fact is written and read in `review_facts`.

use super::choices::{
    a_show, dialogue, flagged, for_the_deaf, group, other_lines, sheet_of, short_sheet_of, without, Movie, COMMENTARY,
    FRA_AC3_6CH, GER_AC3_2CH, MOVIE, NAMELESS_AC3_2CH, SPA_AC3_6CH,
};
use super::extras::{disc_with, held_after_its_copy, keeping, sheet_with};
use super::folders::{asked_with, gone, held_for_the_folder, inputs_of, nothing_at_the_path_of};
use super::*;
use crate::disc::StreamKind;
use crate::folders::WorkFolder;
use crate::ipc::MAX_LINE_BYTES;
use crate::keep::{todays_answers, Key, Pass};
use crate::menu::AudioRole;
use crate::review_facts::{Became, DocTrack, Fact, NoOwnSound, NotChangeable};
use crate::tracks::audio::AudioDrop;
use crate::tracks::SoundKind;

/// The facts of `doc`'s one point of `kind`.
fn facts_of(doc: &ReviewDoc, kind: PointKind) -> &[Fact] {
    let of_kind: Vec<&Point> = doc.points.iter().filter(|point| point.kind == kind).collect();
    let [point] = of_kind[..] else { panic!("{kind:?}: {:?}", doc.points) };
    &point.facts
}

/// The fact for a reason of the whole job.
fn raised(reason: ReviewReason) -> Fact {
    Fact::Reason { reason, title: None }
}

/// The fact for a reason of the title `key`.
fn raised_by(reason: ReviewReason, key: &str) -> Fact {
    Fact::Reason { reason, title: Some(key.to_string()) }
}

fn key(name: &str) -> String {
    name.to_string()
}

#[test]
fn every_reason_is_a_fact_of_its_point() {
    let check = |doc: &ReviewDoc, reason: ReviewReason| {
        assert!(doc.points.iter().any(|point| point.reasons.contains(&reason)), "{reason:?}: {:?}", doc.points);
        for point in &doc.points {
            let expected: Vec<Fact> = point
                .reasons
                .iter()
                .map(|reason| Fact::Reason { reason: *reason, title: point.title_key.clone() })
                .collect();
            let facts = point.facts.iter().filter(|fact| matches!(fact, Fact::Reason { .. }));
            assert_eq!(facts.cloned().collect::<Vec<Fact>>(), expected, "{reason:?}: {point:?}");
        }
    };
    let disc = film_disc();
    for reason in ReviewReason::ALL {
        for mut held in [record(&disc), tv_record(&disc)] {
            decided(&mut held).reviews = vec![reason];
            check(&sheet(&held, &disc, false), reason);
        }
    }
    // A disc that is held after its copy, as a movie and as a show.
    let disc = copy_disc();
    let mut held = copy_hold(&disc);
    held.titles[0].rip_reviews = vec![ReviewReason::CopyHashErrors];
    held.plan.as_mut().unwrap().reviews.push(ReviewReason::IdentityAmbiguous);
    let mut show = held.clone();
    show.plan.as_mut().unwrap().kind = Kind::Tv;
    show.plan.as_mut().unwrap().identity.tmdb = None;
    for held in [held, show] {
        for reason in [ReviewReason::TitleAmbiguous, ReviewReason::CopyHashErrors, ReviewReason::IdentityAmbiguous] {
            check(&copy_doc(&held, &disc), reason);
        }
    }
}

/// The recorded documents are from before the facts, so what a sheet says is what it said.
#[test]
fn the_facts_change_no_sentence() {
    let disc = film_disc();
    for (doc, recorded) in
        [(sheet(&record(&disc), &disc, false), GATE_GOLDEN), (rivals_with(119), PROPOSAL_GOLDEN)]
    {
        let recorded: ReviewDoc = serde_json::from_str(recorded).unwrap();
        assert!(recorded.points.iter().all(|point| point.facts.is_empty()));
        assert!(recorded.titles.iter().all(|title| title.tracks.is_empty()));
        assert!(doc.points.iter().all(|point| !point.facts.is_empty()), "{:?}", doc.points);
        assert!(doc.titles.iter().all(|title| !title.tracks.is_empty()));
        let said = |doc: &ReviewDoc| doc.points.iter().map(|point| point.sentence.clone()).collect::<Vec<String>>();
        assert_eq!(said(&doc), said(&recorded));
        assert_eq!(render(&doc), render(&recorded));
        // The facts and the tracks are read back as they were written.
        let text = serde_json::to_string(&doc).unwrap();
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), doc);
    }
}

#[test]
fn a_copy_that_is_gone_has_its_day() {
    let disc = film_disc();
    let filed = filed_record(&disc);
    let day = 1_800_604_800;
    for (rip, expected) in [
        (RipCheck::Kept, None),
        (RipCheck::Gone { kept_until_unix: Some(day) }, Some(NotChangeable::Kept { until_unix: day })),
        (RipCheck::Gone { kept_until_unix: None }, Some(NotChangeable::Gone)),
        (RipCheck::Unanswered("timed out"), Some(NotChangeable::NoAnswer)),
        (RipCheck::DeletedEarly { on_unix: day }, Some(NotChangeable::MadeRoom { on_unix: day })),
    ] {
        let doc = doc_with_rip(&filed, &disc, rip);
        assert_eq!(doc.not_changeable, expected);
        assert_eq!(doc.cannot_refile.is_some(), expected.is_some());
    }
    // A held job can be answered, whatever the engine found of its copy.
    let doc = doc_with_rip(&record(&disc), &disc, RipCheck::Gone { kept_until_unix: None });
    assert_eq!((doc.not_changeable, doc.cannot_refile), (None, None));
}

// ---- The titles, the identity and the folder ----

#[test]
fn a_movie_that_is_too_short_names_the_titles_that_are_long_enough() {
    let too_short = || raised(ReviewReason::FilmTooShort);
    let short = |long_enough: &[&str]| {
        let long_enough = long_enough.iter().map(|name| key(name)).collect();
        Fact::ShortMovie { held: HALF, long_enough }
    };
    let disc = film_disc();
    let doc = sheet(&only_short(&disc), &disc, false);
    assert_eq!(facts_of(&doc, PointKind::Titles), [too_short(), short(&[]), Fact::FilesAsItStands]);
    // A title that was copied has its key.
    let disc = rival_disc_of(Some("2:59:00"));
    let held = short_beside_a_title_not_wanted(&disc);
    let doc = built_for(&held, &disc, ReviewWith::default(), None);
    assert_eq!(facts_of(&doc, PointKind::Titles), [too_short(), short(&[RIVAL]), Fact::FilesAsItStands]);
    // With no final path nothing is filed.
    let mut nowhere = held;
    decided(&mut nowhere).path = None;
    let doc = built_for(&nowhere, &disc, ReviewWith::default(), None);
    assert_eq!(facts_of(&doc, PointKind::Titles), [too_short(), short(&[RIVAL])]);
    // One that was not copied has no key in the job. It is there all the same, so that nobody reads that the disc
    // holds no such title.
    let mut held = only_short(&disc);
    held.plan.as_mut().unwrap().evidence.runtime.feature_seconds = vec![10_740];
    let doc = built_for(&held, &disc, ReviewWith::default(), None);
    let left = Fact::NotCopied { count: 1, kind: Kind::Tv };
    assert_eq!(facts_of(&doc, PointKind::Titles), [too_short(), short(&["title05"]), Fact::FilesAsItStands, left]);
    assert!(doc.titles.iter().all(|title| title.key != "title05"));
    // The decision that says how short it is can be missing; the reason is there then.
    let disc = film_disc();
    let mut held = only_short(&disc);
    decided(&mut held).short = None;
    assert_eq!(facts_of(&sheet(&held, &disc, false), PointKind::Titles), [too_short()]);
}

#[test]
fn a_disc_too_short_for_the_movie_that_is_named_says_so_at_the_identity() {
    let disc = film_disc();
    let long = tmdb_of(TmdbKind::Movie, 2, Some(179));
    let doc = built_for(&unknown(&disc), &disc, named(2), Some(&long));
    let short = Fact::ShortMovie { held: ShortFilm { seconds: 7122, runtime_min: 179 }, long_enough: vec![] };
    assert_eq!(facts_of(&doc, PointKind::Identity), [raised(ReviewReason::IdentityUnknown), short]);
}

#[test]
fn two_titles_with_one_name_are_named() {
    let doc = rival_sheet(&rival_disc());
    let one_name = Fact::OneName { titles: vec![key(KEY), key(RIVAL)] };
    let reasons = [ReviewReason::TitleAmbiguous, ReviewReason::PathCollision].map(raised);
    assert_eq!(facts_of(&doc, PointKind::Titles), [&reasons[..], &[one_name]].concat());
}

#[test]
fn an_episode_that_does_not_fit_tmdb_is_named() {
    let disc = film_disc();
    let unlisted = UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) };
    let doc = sheet(&unlisted_tv(&disc, unlisted.clone()), &disc, false);
    let expected =
        [raised(ReviewReason::EpisodeUnlisted), Fact::Unlisted { title: key("t02-00803"), held: unlisted }];
    assert_eq!(facts_of(&doc, PointKind::Titles), expected);
    let disc = disc_of_length("0:12:00");
    let doc = sheet(&length_off_tv(&disc), &disc, false);
    let held = OffLength { season: 1, episodes: vec![1], seconds: 720, listed_min: 47 };
    let expected = [raised(ReviewReason::EpisodeLengthOff), Fact::LengthOff { title: key(KEY), held }];
    assert_eq!(facts_of(&doc, PointKind::Titles), expected);
}

/// RF-E12: what TMDb lists of the old show is no fact of the new one, though its sentence still stands there.
#[test]
fn a_sheet_for_another_movie_or_show_has_no_fact_of_the_old_one() {
    let another = |kind| ReviewWith { identity: Some(TmdbIdentity { kind, id: 900002 }), ..ReviewWith::default() };
    let disc = film_disc();
    let unlisted = unlisted_tv(&disc, UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) });
    for kind in [TmdbKind::Tv, TmdbKind::Movie] {
        let doc = built_for(&unlisted, &disc, another(kind), None);
        let point = titles_point(&doc);
        assert!(point.sentence.contains("TMDb lists 3 episodes in season 1."), "{}", point.sentence);
        assert_eq!(point.facts, [], "{kind:?}");
    }
    let mut colliding = record(&disc);
    decided(&mut colliding).reviews = vec![ReviewReason::PathCollision];
    let short = disc_of_length("0:12:00");
    let rival = rival_disc();
    for (job, scan) in [
        (colliding, &disc),
        (only_short(&disc), &disc),
        (held_as_short(rivals(&rival)), &rival),
        (length_off_tv(&short), &short),
    ] {
        for kind in [TmdbKind::Tv, TmdbKind::Movie] {
            let doc = built_for(&job, scan, another(kind), None);
            let facts: Vec<&Fact> = doc.points.iter().flat_map(|point| &point.facts).collect();
            assert!(facts.iter().all(|fact| **fact == raised(ReviewReason::TitleAmbiguous)), "{facts:?}");
        }
    }
}

#[test]
fn a_library_folder_that_is_not_set_is_a_fact_of_the_sheet_s_kind() {
    let disc = film_disc();
    let settings = Settings::default();
    let mut movie = record(&disc);
    decided(&mut movie).reviews = vec![];
    for (held, kind) in [(movie, Kind::Movie), (tv_record(&disc), Kind::Tv)] {
        let doc = build(&DocInputs { settings: &settings, ..inputs_of(&held, &disc) }).unwrap();
        assert!(facts_of(&doc, PointKind::Titles).contains(&Fact::NoLibraryFolder { kind }), "{:?}", doc.points);
    }
}

#[test]
fn the_folder_point_says_what_became_of_the_folders() {
    const BY_HAND: &str = "Synthetic Movie (2001)";
    let disc = film_disc();
    let held = held_for_the_folder(&disc);
    let facts = |folder: Option<&WorkFolder>| {
        let doc = build(&DocInputs { folder, ..inputs_of(&held, &disc) }).unwrap();
        facts_of(&doc, PointKind::Folder).to_vec()
    };
    let asked = || raised(ReviewReason::FolderFound);
    let found = |count| Fact::FoldersFound { count };
    let lost = |name: &str| Fact::FolderGone { name: name.to_string() };
    assert_eq!(facts(Some(&asked_with(&[BY_HAND]))), [asked(), found(1)]);
    assert_eq!(facts(Some(&asked_with(&[BY_HAND, "Synthetic Movie (2002)"]))), [asked(), found(2)]);
    assert_eq!(facts(Some(&gone(BY_HAND, &["Synthetic Movie (2002)"]))), [asked(), lost(BY_HAND), found(1)]);
    // The name is as the library had it: who prints it cleans it.
    assert_eq!(facts(Some(&gone("Syn\u{202e}thetic", &[]))), [asked(), lost("Syn\u{202e}thetic")]);
    assert_eq!(facts(None), [asked(), Fact::FoldersNotListed]);
}

#[test]
fn a_path_with_nothing_at_it_is_a_fact_of_its_title() {
    let disc = film_disc();
    let mut held = record(&disc);
    decided(&mut held).reviews = vec![ReviewReason::PathCollision];
    let collision = || raised_by(ReviewReason::PathCollision, KEY);
    assert_eq!(facts_of(&sheet(&held, &disc, false), PointKind::Collision), [collision()]);
    let doc = nothing_at_the_path_of(&held, &disc);
    assert_eq!(facts_of(&doc, PointKind::Collision), [collision(), Fact::NothingThere { title: key(KEY) }]);
}

/// Nothing is taken out of a copy yet, so there is no track to list.
#[test]
fn a_disc_that_was_copied_whole_has_no_tracks() {
    let disc = disc_with(&["1:57:00"]);
    let mut held = held_after_its_copy(&disc);
    held.plan.as_mut().unwrap().titles[1].role = PlannedRole::Feature { edition: None, theatrical: false };
    held.plan.as_mut().unwrap().reviews = vec![ReviewReason::TitleAmbiguous];
    let ambiguous = || raised(ReviewReason::TitleAmbiguous);
    let doc = sheet_with(&held, &disc, &library_folders());
    assert_eq!(facts_of(&doc, PointKind::Titles), [ambiguous(), Fact::CopiedWhole]);
    assert!(doc.titles.len() == 2 && doc.titles.iter().all(|title| title.tracks.is_empty()));
    let doc = sheet_with(&held, &disc, &keeping());
    assert_eq!(facts_of(&doc, PointKind::Titles), [ambiguous(), Fact::CopiedWhole, Fact::LeftOpenIsExtra]);
    // A show's sheet does not keep what is left open.
    held.plan.as_mut().unwrap().kind = Kind::Tv;
    held.plan.as_mut().unwrap().identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 1 });
    let doc = sheet_with(&held, &disc, &keeping());
    let facts = facts_of(&doc, PointKind::Titles);
    assert!(doc.tv && facts.contains(&Fact::CopiedWhole) && !facts.contains(&Fact::LeftOpenIsExtra), "{facts:?}");
}

// ---- The sound and the subtitles ----

#[test]
fn each_text_of_a_missing_sound_is_a_fact() {
    let german = |changes: &[(Key, &str)]| group(&[&[(Key::SoundLanguages, "deu")], changes].concat());
    let marked = flagged(GER_AC3_2CH, COMMENTARY);
    let nothing = Overrides::default();
    let drop = AudioTrackOverride { title: SCAN_TITLE, stream: 2, action: AudioOverride::Drop };
    let dropped = Overrides { audio: vec![drop], ..Overrides::default() };
    let of = |streams: &[&[(u32, &str)]]| Movie::of("es", streams);
    let both = || of(&[SPA_AC3_6CH, GER_AC3_2CH]);
    let described = AudioRole::AudioDescription;
    let nameless = NAMELESS_AC3_2CH;
    for (movie, keep, answers, why, text) in [
        (of(&[SPA_AC3_6CH, FRA_AC3_6CH]), german(&[]), &nothing, NoOwnSound::NoneWanted, NO_WANTED_AUDIO),
        (both(), german(&[]), &dropped, NoOwnSound::NoneKept, NONE_KEPT),
        (of(&[SPA_AC3_6CH, &marked]), german(&[]), &nothing, NoOwnSound::OnlySpecial, ONLY_SPECIAL_AUDIO),
        (
            both().talks_over(1, 2),
            german(&[(Key::Commentaries, "keep")]),
            &nothing,
            NoOwnSound::MayBeCommentary,
            MAY_BE_COMMENTARY,
        ),
        (of(&[SPA_AC3_6CH, nameless]), german(&[]), &nothing, NoOwnSound::OneWithoutLanguage, ONE_WITHOUT_LANGUAGE),
        (
            of(&[SPA_AC3_6CH, nameless, nameless]),
            german(&[]),
            &nothing,
            NoOwnSound::SomeWithoutLanguage,
            SOME_WITHOUT_LANGUAGE,
        ),
        (
            both().calls(2, AudioRole::Commentary),
            german(&[]),
            &nothing,
            NoOwnSound::MenuSaysCommentary,
            MENU_SAYS_COMMENTARY,
        ),
        (both().calls(2, described), german(&[]), &nothing, NoOwnSound::MenuSaysForBlind, MENU_SAYS_FOR_BLIND),
    ] {
        let held = movie.held(&keep, None, answers);
        let doc = sheet_of(&held, &movie.disc, Some(&keep));
        assert_eq!(audio_point(&doc).sentence, format!("Audio: {text}"));
        let no_sound = raised_by(ReviewReason::NoWantedAudio, MOVIE);
        assert_eq!(audio_point(&doc).facts, [no_sound.clone(), Fact::NoOwnSound { title: key(MOVIE), why }]);
        // A job from before the choices says one thing of every such title.
        let before = sheet_of(&held, &movie.disc, None);
        let why = NoOwnSound::NoneWanted;
        assert_eq!(audio_point(&before).facts, [no_sound, Fact::NoOwnSound { title: key(MOVIE), why }]);
    }
}

/// Where only a check without a result raised a reason, nobody found what the reason says, so it is no fact.
#[test]
fn a_check_without_a_result_is_a_fact_of_its_own() {
    let keep = todays_answers();
    let facts = |movie: &Movie, kind: PointKind| {
        let held = movie.first(&keep);
        let missing = held.titles[0].decision.as_ref().unwrap().missing.clone();
        let doc = short_sheet_of(&held, &movie.disc, Some(&keep));
        let not_measured = |pass| Fact::NotMeasured { title: key(MOVIE), pass };
        (facts_of(&doc, kind).to_vec(), missing.into_iter().map(not_measured).collect::<Vec<Fact>>())
    };
    let (said, missing) = facts(&without(&[(Pass::Levels, &[1]), (Pass::Checksums, &[2])]), PointKind::Audio);
    assert_eq!((said.len(), &said), (2, &missing));
    let (said, missing) = facts(&without(&[(Pass::Subtitles, &[4, 5])]), PointKind::Subtitles);
    assert_eq!((said.len(), &said), (1, &missing));
    // Beside another reason, and beside another cause of the same one.
    let (said, missing) = facts(&without(&[(Pass::Checksums, &[1])]).talks_over(1, 2), PointKind::Audio);
    assert_eq!(said, [&missing[..], &[raised_by(ReviewReason::CommentaryDetected, MOVIE)]].concat());
    let movie = without(&[(Pass::Levels, &[1, 2])]).calls(1, AudioRole::Commentary);
    let (said, missing) = facts(&movie, PointKind::Audio);
    let menu = Fact::MenuOnMain { title: key(MOVIE), role: Some(AudioRole::Commentary) };
    assert_eq!(said, [&[raised_by(ReviewReason::AudioReferenceUnclear, MOVIE), menu][..], &missing].concat());
}

#[test]
fn a_doubt_of_the_menu_names_what_it_calls_the_main_track() {
    let dolby = |channels: &'static str, rate: &'static str| {
        [(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, rate), (14, channels)]
    };
    let [quiet, mono, stereo] = [dolby("1", "192 Kb/s"), dolby("1", "640 Kb/s"), dolby("2", "448 Kb/s")];
    let keep = group(&[(Key::Commentaries, "keep")]);
    let todays = todays_answers();
    let unclear = || raised_by(ReviewReason::AudioReferenceUnclear, MOVIE);
    for (movie, keep, role) in [
        (without(&[]).calls(1, AudioRole::Commentary), &todays, Some(AudioRole::Commentary)),
        (without(&[]).calls(1, AudioRole::AudioDescription), &keep, Some(AudioRole::AudioDescription)),
        // It names another track, and without that one the main track would change.
        (Movie::of("en", &[&quiet, &mono, &stereo]).calls(1, AudioRole::Commentary), &todays, None),
    ] {
        let doc = short_sheet_of(&movie.first(keep), &movie.disc, Some(keep));
        assert_eq!(facts_of(&doc, PointKind::Audio), [unclear(), Fact::MenuOnMain { title: key(MOVIE), role }]);
    }
}

/// A point for several episodes has the facts of each of them.
#[test]
fn a_point_for_two_episodes_has_the_facts_of_both() {
    let keep = todays_answers();
    let disc = rival_disc();
    let mut show = a_show(&disc);
    for title in &mut show.titles {
        title.decision.as_mut().unwrap().reviews = vec![ReviewReason::CommentaryDetected];
    }
    let doc = short_sheet_of(&show, &disc, Some(&keep));
    let expected = [KEY, RIVAL].map(|title| raised_by(ReviewReason::CommentaryDetected, title));
    assert_eq!(facts_of(&doc, PointKind::Audio), expected);
    assert_eq!(audio_point(&doc).group, [KEY, RIVAL]);
}

// ---- The tracks ----

#[test]
fn the_tracks_of_a_video_are_all_there() {
    // The stream MakeMKV makes for the forced parts of the one before it, which has none here.
    let forced = flagged(ENG_PGS, "6144");
    let streams: &[&[(u32, &str)]] =
        &[SPA_AC3_6CH, ENG_TRUEHD_ATMOS, GER_AC3_2CH, ENG_PGS, ENG_PGS, &forced, ENG_PGS, FRA_PGS];
    let mut movie = Movie::of("es", streams);
    movie.events = BTreeMap::from([(4, dialogue()), (5, for_the_deaf()), (7, other_lines())]);
    let keep = todays_answers();
    let held = movie.first(&keep);
    let doc = sheet_of(&held, &movie.disc, Some(&keep));
    let tracks = &doc.titles[0].tracks;
    assert_eq!(tracks.iter().map(|track| track.stream).collect::<Vec<u32>>(), (1..=8).collect::<Vec<u32>>());
    let decision = held.titles[0].decision.as_ref().unwrap();
    let how = |stream: u32| {
        decision.subtitles.kept.iter().find(|track| track.stream == stream).unwrap().decided_by.clone()
    };
    let sound = |stream: u32, language: &str, codec: &str, channels: u32, became: Became| DocTrack {
        stream,
        kind: StreamKind::Audio,
        language: Some(language.to_string()),
        codec: codec.to_string(),
        object: None,
        channels: Some(channels),
        lines: None,
        became,
        first: false,
        place: None,
    };
    let subtitles = |stream: u32, language: &str, lines: Option<usize>, became: Became| DocTrack {
        kind: StreamKind::Subtitles,
        channels: None,
        lines,
        ..sound(stream, language, "PGS", 0, became)
    };
    let kept = Became::KeptSound { kind: None };
    let out = |why| Became::LeftOutSubtitles { why, by_rules: true };
    let said = |role, stream| Became::KeptSubtitles { role, commentary: false, how: how(stream) };
    let language = Became::LeftOutSound { why: AudioDrop::UnwantedLanguage, by_rules: true };
    let expected = [
        DocTrack { first: true, ..sound(1, "spa", "Dolby Digital", 6, kept.clone()) },
        DocTrack { object: Some(crate::codec::ObjectAudio::Atmos), ..sound(2, "eng", "TrueHD", 8, kept) },
        sound(3, "deu", "Dolby Digital", 2, language),
        DocTrack { first: true, ..subtitles(4, "eng", Some(1000), said(SubtitleRole::Regular, 4)) },
        subtitles(5, "eng", Some(1200), said(SubtitleRole::Sdh, 5)),
        subtitles(6, "eng", None, out(SubtitleDrop::DerivedForcedOnlyEmpty)),
        subtitles(7, "eng", None, out(SubtitleDrop::OutsideDialogueGroup)),
        subtitles(8, "fra", None, out(SubtitleDrop::OtherLanguage)),
    ];
    assert_eq!(tracks[..], expected);
    // The one that plays first is the one of the file.
    let first: Vec<u32> = tracks.iter().filter(|track| track.first).map(|track| track.stream).collect();
    let plays = decision.layout.tracks.iter().filter(|track| track.default && track.kind != StreamKind::Video);
    assert_eq!(first, plays.map(|track| track.stream).collect::<Vec<u32>>());
}

/// What a track is, and whether the user's own word left it out, are as the decision has them.
#[test]
fn a_track_says_what_it_is_and_who_left_it_out() {
    let marked = flagged(ENG_AC3_2CH, COMMENTARY);
    let mut movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, &marked, ENG_AC3_2CH, ENG_PGS, ENG_PGS]);
    movie.events = BTreeMap::from([(4, dialogue()), (5, for_the_deaf())]);
    let keep = group(&[(Key::Commentaries, "keep")]);
    let answers = Overrides {
        audio: vec![AudioTrackOverride { title: SCAN_TITLE, stream: 3, action: AudioOverride::Drop }],
        subtitles: vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 5, action: SubtitleOverride::Drop }],
        ..Overrides::default()
    };
    let mut held = movie.held(&keep, None, &answers);
    let became = |held: &JobRecord| -> Vec<Became> {
        let doc = sheet_of(held, &movie.disc, Some(&keep));
        doc.titles[0].tracks.iter().map(|track| track.became.clone()).collect()
    };
    let all = became(&held);
    assert_eq!(all[1], Became::KeptSound { kind: Some(SoundKind::Commentary) });
    assert_eq!(all[2], Became::LeftOutSound { why: AudioDrop::Reviewed, by_rules: false });
    assert_eq!(all[4], Became::LeftOutSubtitles { why: SubtitleDrop::Reviewed, by_rules: false });
    // A track that the decision does not speak of is listed, and nothing is said of it.
    decided(&mut held).audio.dropped.clear();
    assert_eq!(became(&held)[2], Became::Other);
}

/// Only a title without a decision has no tracks: one that is not wanted keeps them, though it has no track items.
#[test]
fn a_title_without_a_decision_has_no_tracks() {
    let disc = rival_disc();
    let mut two = rivals(&disc);
    two.plan.as_mut().unwrap().titles[1].role = PlannedRole::NotWanted;
    let count = |held: &JobRecord| {
        let doc = sheet(held, &disc, false);
        doc.titles.iter().map(|title| title.tracks.len()).collect::<Vec<usize>>()
    };
    assert_eq!(count(&two), [6, 3]);
    two.titles[1].decision = None;
    assert_eq!(count(&two), [6, 0]);
}

/// 50 titles with 40 tracks each and everything listed still fit in one line of the pipe.
#[test]
fn a_large_sheet_stays_small() {
    type Attrs<'a> = &'a [(u32, &'a str)];
    const TITLES: u32 = 50;
    let sound = [ENG_TRUEHD_ATMOS, ENG_AC3_2CH, SPA_AC3_6CH, GER_AC3_2CH, FRA_AC3_6CH];
    let streams: Vec<(u32, Attrs)> = (0..)
        .zip([UHD_VIDEO].into_iter().chain(sound.into_iter().cycle().take(10)))
        .chain((11..=40).map(|stream| (stream, if stream % 2 == 0 { ENG_PGS } else { FRA_PGS })))
        .collect();
    let names: Vec<(String, String)> =
        (0..TITLES).map(|at| (format!("{:05}.mpls", 800 + at), format!("{}", 100 + at))).collect();
    let attrs: Vec<Vec<(u32, &str)>> = names
        .iter()
        .map(|(playlist, segment)| {
            vec![(8, "12"), (9, "0:44:00"), (11, "9000000000"), (16, playlist.as_str()), (26, segment.as_str())]
        })
        .collect();
    let titles: Vec<(u32, Attrs, &[(u32, Attrs)])> =
        (0..).zip(&attrs).map(|(at, attrs)| (at, attrs.as_slice(), streams.as_slice())).collect();
    let disc = disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap();

    let mut held = tv_record(&film_disc());
    let first = held.titles[0].clone();
    let planned = held.plan.as_ref().unwrap().titles[0].clone();
    let kept = held.titles[0].decision.as_ref().unwrap().audio.kept[1].clone();
    let key_of = |at: u32| format!("t{at:02}-{:05}", 800 + at);
    held.plan.as_mut().unwrap().titles = (0..TITLES)
        .map(|at| PlannedTitle { key: key_of(at), title: at, ..planned.clone() })
        .collect();
    held.titles = (0..TITLES)
        .map(|at| {
            let mut title = TitleRecord { key: key_of(at), scan_title: at, ..first.clone() };
            let decision = title.decision.as_mut().unwrap();
            decision.title_key = key_of(at);
            decision.reviews = vec![ReviewReason::CommentaryDetected, ReviewReason::SubtitleAmbiguous];
            decision.audio.kept = (1..=5).map(|stream| AudioTrack { stream, ..kept.clone() }).collect();
            decision.audio.dropped = (6..=10).map(|stream| (stream, AudioDrop::UnwantedLanguage)).collect();
            decision.subtitles.kept = (11..=30).map(|stream| kept_subtitle(stream, 1000)).collect();
            decision.subtitles.dropped = (31..=40).map(|stream| (stream, SubtitleDrop::OutsideDialogueGroup)).collect();
            title
        })
        .collect();
    let file = |at: u32| format!("//homeserver/media/staging/job-1/rip/{}/title.mkv", key_of(at));
    let staged: BTreeMap<String, String> = (0..TITLES).map(|at| (key_of(at), file(at))).collect();
    // As many lines as the engine reads of a track, each of the longest kind.
    let three = vec!["w".repeat(LINE_WIDTH); LINE_MOMENTS.len()];
    let lines: BTreeMap<(String, u32), Vec<String>> = (0..TITLES)
        .flat_map(|at| (11..=40).map(move |stream| (at, stream)))
        .map(|(at, stream)| ((key_of(at), stream), three.clone()))
        .collect();
    let settings = Settings { keep: Some(todays_answers()), ..library_folders() };
    let all = DocInputs { all: true, staged: &staged, lines: &lines, settings: &settings, ..inputs_of(&held, &disc) };
    let doc = build(&all).unwrap();
    assert_eq!(doc.titles.iter().map(|title| title.tracks.len()).sum::<usize>(), 50 * 40);
    let (whole, before) = (serde_json::to_string(&doc).unwrap().len(), without_facts(doc));
    let before = serde_json::to_string(&before).unwrap().len();
    println!("a large sheet: {whole} bytes, {before} without the facts and the tracks");
    assert!(whole < MAX_LINE_BYTES, "{whole}");
}
