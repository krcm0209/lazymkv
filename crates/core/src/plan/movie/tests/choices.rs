//! Tests of the film rules over the user's answers (the what-to-keep design, parts 5.3, 9.4 and 9.6): the variants of a
//! cut and the versions of a film.

use super::*;
use crate::keep::{Language, SoundLanguages};

/// English sound and a second English track, the one with audio description.
const ENG_DESCRIBED: &[&[(u32, &str)]] = &[ENG_AC3, ENG_AC3_2CH];

/// Answers that keep sound in these languages, and sound for blind viewers as `blind` says.
fn chosen(sound_languages: SoundLanguages, blind: KeepOrLeave) -> Answers {
    Answers { sound_languages, sound_for_blind: blind, before_choices: false, ..today() }
}

/// A list of languages, each given by its code.
fn list(codes: &[&str]) -> SoundLanguages {
    SoundLanguages::List(codes.iter().map(|code| Language::Code(code.to_string())).collect())
}

/// Today's sound, and these versions of a film.
fn versions(cuts: Cuts) -> Answers {
    Answers { cuts, before_choices: false, ..today() }
}

/// `found_as` where TheDiscDB names the titles of `listed` as its main movies, the first as "Film".
fn found(disc: &Disc, listed: &[u32], original: Option<&str>, answers: &Answers) -> MoviePlan {
    let listed: Vec<(u32, &str)> = listed.iter().copied().zip(["Film", "Film (Japanese Version)"]).collect();
    found_as(disc, "Film", &listed, original, answers)
}

/// The film rules in the planner's order: the title rule before the film is known, then with its original language the
/// versions, each cut's variant and the notes. TheDiscDB calls the film `film`, and its main movies are `listed`: each
/// one's scan title and item title. Where the disc has no such title, the record does not match the scan.
fn found_as<'a>(
    disc: &Disc,
    film: impl Into<Option<&'a str>>,
    listed: &[(u32, &str)],
    original: Option<&str>,
    answers: &Answers,
) -> MoviePlan {
    let settings = Settings::default();
    let groups = groups_of(disc, &settings);
    let items: Vec<&str> = listed.iter().map(|(_, item)| *item).collect();
    let database = record(film.into(), &items);
    let matches: BTreeMap<u32, u32> = (0..).zip(listed.iter().map(|(title, _)| *title)).collect();
    let outcome =
        movie_plan(disc, Some(&database), &matches, &groups, &wanted_languages(None), &settings, answers);
    let StructureOutcome::Plan(mut found) = outcome else { panic!("the rules give a plan") };
    let (work, candidates) = (wanted_languages(original), candidates_of(&groups));
    settle_versions(disc, Some(&database), &mut found, answers);
    take_variants(disc, &mut found, &work, &candidates, answers);
    let notes = variant_notes(disc, &found, &work, &candidates, answers);
    found.notes.extend(notes);
    found
}

/// The notes `title_left_out` with these details.
fn left_out(details: &[&str]) -> Vec<Noted> {
    details
        .iter()
        .map(|detail| Noted { note: Note::TitleLeftOut, stream: None, detail: detail.to_string() })
        .collect()
}

/// The note of a cut that TheDiscDB does not list, for this title and its label.
fn unlisted(title: u32, label: &str) -> Vec<Noted> {
    let detail = format!("title {title}'s label {label} names a cut TheDiscDB does not list as a main movie");
    vec![Noted { note: Note::UnlistedLabelCut, stream: None, detail }]
}

/// One cut in three variants: English (title 1), English and Japanese (2), and English, Spanish and French (3).
fn three_variants() -> Disc {
    java_disc(&[
        (1, "FPL_MainFeature", &[ENG_AC3]),
        (2, "FPL_MainFeature_JPN", &[ENG_AC3, JPN_AC3]),
        (3, "FPL_MainFeature_SPA", &[ENG_AC3, SPA_AC3, FRA_AC3]),
    ])
}

/// A Java disc whose titles are (number, seconds, comment), each with English sound and one clip of its own.
fn lasting(titles: &[(u32, u32, &str)]) -> Disc {
    let rows: Vec<(u32, &str, &[&[(u32, &str)]])> =
        titles.iter().map(|&(number, _, comment)| (number, comment, &[ENG_AC3][..])).collect();
    let mut disc = java_disc(&rows);
    for &(number, seconds, _) in titles {
        disc.titles.get_mut(&number).expect("the title").seconds = Some(seconds);
    }
    disc
}

/// A Blu-ray that nothing names: 100 minutes of clips 1, 2, 3 and 4 (title 1), and 80 minutes of each of these segment
/// maps (titles 2 and on).
fn by_clips(shorter: &[&str]) -> Disc {
    let mut rows: Vec<(u32, &str, &str, &str, &[&[(u32, &str)]])> =
        vec![(1, "1:40:00", "16", "1,2,3,4", &[ENG_AC3][..])];
    rows.extend((2..).zip(shorter).map(|(number, map)| (number, "1:20:00", "16", *map, &[ENG_AC3][..])));
    structure_disc(&rows)
}

/// Rule 3's plan of a disc that someone calls a movie, so that rule 3.1 is not asked.
fn called_a_movie(disc: &Disc, cuts: Cuts) -> MoviePlan {
    let settings = Settings::default();
    by_structure_as_movie(disc, &groups_of(disc, &settings), &settings, &versions(cuts))
}

/// The planned titles.
fn titles(found: &MoviePlan) -> Vec<u32> {
    found.features.iter().map(|feature| feature.title).collect()
}

/// The one feature of a plan of the bare cut: this title, with these siblings.
fn bare_cut(title: u32, siblings: &[u32]) -> Vec<Feature> {
    vec![feature(title, Some("Theatrical Cut"), true, siblings)]
}

#[test]
fn the_variant_with_the_most_chosen_languages_is_taken() {
    let disc = three_variants();
    let japanese = found(&disc, &[], None, &chosen(list(&["eng", "jpn"]), KeepOrLeave::LeaveOut));
    assert_eq!((japanese.rule, japanese.confidence), (TitleRule::Labels, 0.90));
    assert_eq!((japanese.features, japanese.notes), (bare_cut(2, &[1, 3]), vec![]));
    let every = chosen(SoundLanguages::Every, KeepOrLeave::LeaveOut);
    let all = found(&disc, &[], None, &every);
    assert_eq!(all.features, bare_cut(3, &[1, 2]));
    assert_eq!(all.notes, left_out(&["title 2, another variant of title 3, has Japanese sound that title 3 lacks"]));
    let before = found(&disc, &[], None, &today());
    assert_eq!((before.features, before.notes), (bare_cut(1, &[2, 3]), vec![]));
    // Two languages in one note, and a tie goes to the variant without a language suffix.
    let tied = java_disc(&[
        (1, "FPL_MainFeature_SPA", &[SPA_AC3, FRA_AC3]),
        (2, "FPL_MainFeature", &[ENG_AC3, JPN_AC3]),
    ]);
    let tied = found(&tied, &[], None, &every);
    assert_eq!(tied.features, bare_cut(2, &[1]));
    let two = "title 1, another variant of title 2, has Spanish and French sound that title 2 lacks";
    assert_eq!(tied.notes, left_out(&[two]));
}

#[test]
fn a_cut_s_language_is_taken_under_thediscdb_too() {
    let mut disc = three_variants();
    disc.titles.get_mut(&2).expect("title 2").seconds = Some(6060);
    let japanese = chosen(list(&["eng", "jpn"]), KeepOrLeave::LeaveOut);
    let taken = found(&disc, &[1], None, &japanese);
    // The name and the confidence are the listed title's; the length is that of the title that is ripped.
    assert_eq!((taken.rule, taken.confidence), (TitleRule::Database, 0.98));
    assert_eq!((taken.features, taken.feature_seconds), (bare_cut(2, &[1]), vec![Some(6060)]));
    assert_eq!((taken.reviews, taken.notes), (vec![], vec![]));
    assert_eq!(
        taken.evidence.last().map(String::as_str),
        Some("title 2 has sound in more of the chosen languages than title 1, another variant of its cut")
    );
    let before = found(&disc, &[1], None, &today());
    assert_eq!((before.features, before.notes), (bare_cut(1, &[]), vec![]));
    // Two titles that TheDiscDB lists are two main movies, whatever their labels say.
    let both = found(&disc, &[1, 2], None, &japanese);
    assert_eq!(both.features.iter().map(|feature| feature.title).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(both.notes, vec![]);
    // Labels are read only while Java is in use.
    disc.java_in_use = false;
    let unread = found(&disc, &[1], None, &japanese);
    assert_eq!((unread.features, unread.notes), (vec![feature(1, None, true, &[])], vec![]));
    // A cut that TheDiscDB does not list is chosen before the film's own language is known, and again after it. Its
    // note names the title that is planned in the end, so that the user can give that one its name.
    let second_cut = java_disc(&[
        (1, "FPL_MainFeature_UR", &[ENG_AC3]),
        (2, "FPL_MainFeature_R", &[ENG_AC3]),
        (3, "FPL_MainFeature_R_JPN", &[JPN_AC3]),
    ]);
    let own = chosen(SoundLanguages::List(vec![Language::Own]), KeepOrLeave::LeaveOut);
    let again = found(&second_cut, &[1], Some("ja"), &own);
    assert_eq!(again.features, vec![feature(1, Some("Unrated Cut"), false, &[]), feature(3, None, false, &[2])]);
    assert_eq!((again.reviews, again.confidence), (vec![ReviewReason::UnnamedCut], 0.98));
    assert_eq!(again.notes, unlisted(3, "FPL_MainFeature_R_JPN"));
}

#[test]
fn a_title_that_thediscdb_lists_takes_no_other_s_place() {
    let disc = java_disc(&[
        (1, "FPL_MainFeature", &[ENG_AC3, JPN_AC3]),
        (2, "FPL_MainFeature_ENG", &[ENG_AC3]),
        (3, "FPL_MainFeature_SPA", &[ENG_AC3, JPN_AC3, SPA_AC3]),
    ]);
    // Title 3 takes the place of title 1. Title 1 has more languages than title 2, but it is a main movie of its own.
    let all_three = chosen(list(&["eng", "jpn", "spa"]), KeepOrLeave::LeaveOut);
    let both = found(&disc, &[1, 2], None, &all_three);
    assert_eq!(both.features.iter().map(|feature| feature.title).collect::<Vec<_>>(), [3, 2]);
    assert_eq!((&both.features[0].siblings[..], &both.features[1].siblings[..]), (&[1][..], &[][..]));
}

#[test]
fn a_narrative_variant_with_every_track_takes_the_cut_s_place() {
    let disc =
        java_disc(&[(1, "FPL_MainFeature", &[ENG_AC3]), (2, "FPL_MainFeature_Narrative", ENG_DESCRIBED)]);
    let keep = chosen(list(&["eng"]), KeepOrLeave::Keep);
    let leave = chosen(list(&["eng"]), KeepOrLeave::LeaveOut);
    for (listed, confidence) in [(&[][..], 0.90), (&[1][..], 0.98)] {
        let described = found(&disc, listed, None, &keep);
        assert_eq!((described.features, described.notes), (bare_cut(2, &[1]), vec![]), "{listed:?}");
        assert_eq!((described.confidence, described.reviews), (confidence, vec![]), "{listed:?}");
        assert_eq!(
            described.evidence.last().map(String::as_str),
            Some("title 2, with audio description, has all tracks of title 1"),
            "{listed:?}"
        );
        let plain = found(&disc, listed, None, &leave);
        assert_eq!((plain.features, plain.notes), (bare_cut(1, &[]), vec![]), "{listed:?}");
    }
    // The first of two that has every track is taken, and the one passed over gets no note.
    let two = java_disc(&[
        (1, "FPL_MainFeature", &[ENG_AC3]),
        (2, "FPL_MainFeature_Narrative", &[ENG_AC3_2CH]),
        (3, "FPL_MainFeature_Narrative", ENG_DESCRIBED),
        (4, "FPL_MainFeature_Narrative", ENG_DESCRIBED),
    ]);
    let described = found(&two, &[], None, &keep);
    assert_eq!((described.features, described.notes), (bare_cut(3, &[1]), vec![]));
}

#[test]
fn a_narrative_variant_that_lacks_a_track_stays_out() {
    let disc = java_disc(&[
        (1, "FPL_MainFeature", &[ENG_AC3, SPA_AC3]),
        (2, "FPL_MainFeature_Narrative", ENG_DESCRIBED),
    ]);
    let kept = found(&disc, &[], None, &chosen(list(&["eng"]), KeepOrLeave::Keep));
    assert_eq!(kept.features, bare_cut(1, &[]));
    let lacks = "title 2, the variant with audio description, lacks a track of title 1, so title 1 is kept";
    assert_eq!(kept.notes, left_out(&[lacks]));
    // The languages come first: the narrative variant is held against the variant that they chose.
    let disc = java_disc(&[
        (1, "FPL_MainFeature", &[ENG_AC3]),
        (2, "FPL_MainFeature_JPN", &[ENG_AC3, JPN_AC3]),
        (3, "FPL_MainFeature_Narrative", ENG_DESCRIBED),
    ]);
    for listed in [&[][..], &[1][..]] {
        let kept = found(&disc, listed, None, &chosen(list(&["eng", "jpn"]), KeepOrLeave::Keep));
        assert_eq!(kept.features, bare_cut(2, &[1]), "{listed:?}");
        let lacks = "title 3, the variant with audio description, lacks a track of title 2, so title 2 is kept";
        assert_eq!(kept.notes, left_out(&[lacks]), "{listed:?}");
    }
}

#[test]
fn a_narrative_variant_that_thediscdb_lists_stays() {
    // Title 1 has the audio description already, so title 2 neither takes its place nor gets a note.
    let disc = java_disc(&[
        (1, "FPL_MainFeature_Narrative", ENG_DESCRIBED),
        (2, "FPL_MainFeature_Narrative", ENG_DESCRIBED),
    ]);
    let listed = found(&disc, &[1], None, &chosen(list(&["eng"]), KeepOrLeave::Keep));
    assert_eq!((listed.features, listed.notes), (vec![feature(1, None, true, &[])], vec![]));
}

#[test]
fn a_narrative_variant_belongs_to_its_own_cut() {
    let keep = chosen(list(&["eng"]), KeepOrLeave::Keep);
    let disc = java_disc(&[
        (1, "FPL_MainFeature", &[ENG_AC3]),
        (2, "FPL_MainFeature_UR", &[ENG_AC3]),
        (3, "FPL_MainFeature_UR_Narrative", ENG_DESCRIBED),
    ]);
    let unrated = found(&disc, &[], None, &keep);
    let bare = feature(1, Some("Theatrical Cut"), true, &[]);
    assert_eq!(unrated.features, vec![bare, feature(3, Some("Unrated Cut"), false, &[2])]);
    assert_eq!((unrated.confidence, unrated.notes), (0.90, vec![]));
    // Without a plain title of its cut it is ignored, as today.
    let alone =
        java_disc(&[(1, "FPL_MainFeature", &[ENG_AC3]), (3, "FPL_MainFeature_UR_Narrative", ENG_DESCRIBED)]);
    let alone = found(&alone, &[], None, &keep);
    assert_eq!((alone.features, alone.notes), (bare_cut(1, &[]), vec![]));
    // In a cut that TheDiscDB does not list, the note names the narrative title that is planned.
    let second_cut = java_disc(&[
        (1, "FPL_MainFeature_UR", &[ENG_AC3]),
        (2, "FPL_MainFeature_R", &[ENG_AC3]),
        (3, "FPL_MainFeature_R_Narrative", ENG_DESCRIBED),
    ]);
    let second_cut = found(&second_cut, &[1], None, &keep);
    assert_eq!(second_cut.features, vec![feature(1, Some("Unrated Cut"), false, &[]), feature(3, None, false, &[2])]);
    assert_eq!(second_cut.notes, unlisted(3, "FPL_MainFeature_R_Narrative"));
}

#[test]
fn an_unlisted_cut_that_is_swapped_twice_has_one_note_for_its_last_title() {
    // First the film's own language takes title 3 for title 2, then the narrative variant takes the place of title 3.
    let disc = java_disc(&[
        (1, "FPL_MainFeature_UR", &[ENG_AC3]),
        (2, "FPL_MainFeature_R", &[ENG_AC3]),
        (3, "FPL_MainFeature_R_JPN", &[JPN_AC3]),
        (4, "FPL_MainFeature_R_Narrative", &[JPN_AC3, ENG_AC3_2CH]),
    ]);
    let own = |blind: KeepOrLeave| chosen(SoundLanguages::List(vec![Language::Own]), blind);
    let once = found(&disc, &[1], Some("ja"), &own(KeepOrLeave::LeaveOut));
    assert_eq!(once.features[1], feature(3, None, false, &[2]));
    assert_eq!(once.notes, unlisted(3, "FPL_MainFeature_R_JPN"));
    let twice = found(&disc, &[1], Some("ja"), &own(KeepOrLeave::Keep));
    assert_eq!(twice.features, vec![feature(1, Some("Unrated Cut"), false, &[]), feature(4, None, false, &[2, 3])]);
    assert_eq!(twice.notes, unlisted(4, "FPL_MainFeature_R_Narrative"));
    assert_eq!((twice.reviews, twice.confidence), (vec![ReviewReason::UnnamedCut], 0.98));
}

#[test]
fn longest_and_cinema_settle_only_named_versions() {
    let disc = lasting(&[(1, 6000, "FPL_MainFeature"), (2, 6600, "FPL_MainFeature_EXT")]);
    let extended = feature(2, Some("Extended Cut"), false, &[]);
    let longest = found(&disc, &[], None, &versions(Cuts::Longest));
    assert_eq!((longest.features, longest.feature_seconds), (vec![extended.clone()], vec![Some(6600)]));
    assert_eq!(longest.left_out, vec![(1, Some(6000))]);
    assert_eq!((longest.confidence, longest.reviews), (0.90, vec![]));
    assert_eq!(longest.notes, left_out(&["title 1 is another version of title 2, and only the longest is kept"]));
    let cinema = found(&disc, &[], None, &versions(Cuts::Cinema));
    assert_eq!((cinema.features, cinema.feature_seconds), (bare_cut(1, &[]), vec![Some(6000)]));
    assert_eq!(cinema.left_out, vec![(2, Some(6600))]);
    assert_eq!((cinema.confidence, cinema.reviews), (0.90, vec![]));
    let only = "title 2 is another version of title 1, and only the cinema version is kept";
    assert_eq!(cinema.notes, left_out(&[only]));
    // Every version is kept as today, down to the evidence.
    let every = found(&disc, &[], None, &versions(Cuts::Every));
    assert_eq!(every.features, [bare_cut(1, &[]), vec![extended]].concat());
    assert_eq!(every, found(&disc, &[], None, &today()));

    // Where only the structure speaks, no answer settles anything: the longest may be a decoy.
    let rivals =
        structure_disc(&[(1, "1:40:00", "16", "1", &[ENG_AC3]), (2, "1:35:00", "16", "2", &[ENG_AC3])]);
    let before = found(&rivals, &[], None, &today());
    assert_eq!((titles(&before), &before.reviews[..]), (vec![1, 2], &[ReviewReason::MultipleFeatures][..]));
    for cuts in [Cuts::Every, Cuts::Longest, Cuts::Cinema] {
        assert_eq!(found(&rivals, &[], None, &versions(cuts)), before, "{cuts:?}");
    }
}

#[test]
fn a_named_version_is_settled_under_thediscdb_too() {
    let longest = versions(Cuts::Longest);
    let both = lasting(&[(1, 6000, ""), (2, 6600, "")]);
    let settled = found_as(&both, "Film", &[(1, "Film"), (2, "Film (Extended Cut)")], None, &longest);
    assert_eq!((settled.rule, settled.confidence), (TitleRule::Database, 0.98));
    assert_eq!((settled.features, settled.reviews), (vec![feature(2, Some("Extended Cut"), false, &[])], vec![]));

    // The cut that TheDiscDB does not list is left out, and its own note with it: nobody is asked to name it. Without
    // it, a main movie that has no name is the theatrical one again.
    let left = left_out(&["title 2 is another version of title 1, and only the longest is kept"]);
    let nameless = |theatrical: bool| feature(1, None, theatrical, &[]);
    let bare = feature(1, Some("Theatrical Cut"), true, &[]);
    for (label, beside, alone) in [
        ("FPL_MainFeature", bare.clone(), bare),
        ("", nameless(false), nameless(true)),
        ("FPL_MainFeature_XYZ", nameless(false), nameless(true)),
    ] {
        let disc = lasting(&[(1, 6600, label), (2, 6000, "FPL_MainFeature_EXT")]);
        let every = found(&disc, &[1], None, &versions(Cuts::Every));
        assert_eq!(every.features, vec![beside, feature(2, None, false, &[])], "{label:?}");
        assert_eq!((every.reviews, every.notes), (vec![ReviewReason::UnnamedCut], unlisted(2, "FPL_MainFeature_EXT")));
        let settled = found(&disc, &[1], None, &longest);
        assert_eq!((settled.features, settled.left_out), (vec![alone], vec![(2, Some(6000))]), "{label:?}");
        assert_eq!((settled.confidence, settled.reviews, &settled.notes), (0.98, vec![], &left), "{label:?}");
    }

    // The unlisted cut is the longest. It is kept and has no name, so its note stays for the user who names it.
    let disc = lasting(&[(1, 6000, "FPL_MainFeature"), (2, 6600, "FPL_MainFeature_EXT")]);
    let unnamed = found(&disc, &[1], None, &longest);
    assert_eq!(unnamed.features, vec![feature(2, None, false, &[])]);
    assert_eq!((unnamed.confidence, unnamed.reviews), (0.98, vec![ReviewReason::UnnamedCut]));
    let left = left_out(&["title 1 is another version of title 2, and only the longest is kept"]);
    assert_eq!(unnamed.notes, [unlisted(2, "FPL_MainFeature_EXT"), left].concat());
}

#[test]
fn cinema_goes_by_names() {
    let cinema = versions(Cuts::Cinema);
    let asked = |found: &MoviePlan| (titles(found), found.confidence, found.reviews.clone());
    // The one without a name, beside one that is named otherwise; or the one with the word itself.
    let two = lasting(&[(1, 6000, ""), (2, 6600, "")]);
    for (first, edition) in [("Film", None), ("Film (Theatrical Version)", Some("Theatrical Version"))] {
        let settled = found_as(&two, "Film", &[(1, first), (2, "Film (Extended Cut)")], None, &cinema);
        assert_eq!((settled.features, settled.confidence), (vec![feature(1, edition, true, &[])], 0.98), "{first}");
        assert_eq!(settled.reviews, vec![], "{first}");
    }
    // Two without a name.
    let nameless = found_as(&two, "Film", &[(1, "Film"), (2, "Film")], None, &cinema);
    let unclear = vec![ReviewReason::MultipleFeatures, ReviewReason::UnnamedCut];
    assert_eq!(asked(&nameless), (vec![1, 2], 0.60, unclear.clone()));

    // A cut that TheDiscDB does not list goes by its label. It is the film's one file then and needs no name, so the
    // note that asks for one goes.
    for label in ["FPL_MainFeature", "FPL_MainFeature_R", "FPL_MainFeature_JPN"] {
        let disc = lasting(&[(1, 6600, ""), (2, 6000, label)]);
        let settled = found_as(&disc, "Film", &[(1, "Film (Extended Cut)")], None, &cinema);
        assert_eq!((settled.features, settled.confidence), (vec![feature(2, None, true, &[])], 0.98), "{label}");
        assert_eq!((settled.reviews, settled.left_out), (vec![], vec![(1, Some(6600))]), "{label}");
        let only = "title 1 is another version of title 2, and only the cinema version is kept";
        assert_eq!(settled.notes, left_out(&[only]), "{label}");
    }

    // Beside a main movie without a name the two sources disagree: TheDiscDB calls that one the film, and the label the
    // other. So the label alone settles nothing (KP2-E20). An edition with the word does.
    for main in ["", "FPL_MainFeature_XYZ"] {
        for label in ["FPL_MainFeature", "FPL_MainFeature_R", "FPL_MainFeature_JPN"] {
            let disc = lasting(&[(1, 6600, main), (2, 6000, label)]);
            let disagreed = found(&disc, &[1], None, &cinema);
            assert_eq!(asked(&disagreed), (vec![1, 2], 0.60, unclear.clone()), "{main:?} {label}");
            assert_eq!((disagreed.left_out, disagreed.notes), (vec![], unlisted(2, label)), "{main:?} {label}");
        }
    }
    let worded = found_as(&two, "Film", &[(1, "Film"), (2, "Film (Theatrical Version)")], None, &cinema);
    assert_eq!(asked(&worded), (vec![2], 0.98, vec![]));

    // Between two main movies it is the same where only a label names one of them. TheDiscDB calls both the film.
    let same_name = vec![ReviewReason::TitleAmbiguous, ReviewReason::MultipleFeatures];
    for (first, second, reviews) in [
        ("", "FPL_MainFeature", &same_name),
        ("FPL_MainFeature_XYZ", "FPL_MainFeature_R", &same_name),
        ("FPL_MainFeature", "", &unclear),
    ] {
        let disc = lasting(&[(1, 6600, first), (2, 6000, second)]);
        let listed = found_as(&disc, "Film", &[(1, "Film"), (2, "Film")], None, &cinema);
        assert_eq!(asked(&listed), (vec![1, 2], 0.60, reviews.clone()), "{first:?} {second:?}");
    }

    // Nobody knows what `_XYZ` is, so the main movie beside it need not be the cinema version.
    let disc = lasting(&[(1, 6000, ""), (2, 6600, "FPL_MainFeature_XYZ")]);
    let unknown = found(&disc, &[1], None, &cinema);
    assert_eq!(asked(&unknown), (vec![1, 2], 0.60, unclear));
    assert_eq!((unknown.left_out, unknown.notes), (vec![], unlisted(2, "FPL_MainFeature_XYZ")));

    // A narrative label belongs to the cut without a suffix, so beside that cut's plain title it leaves two (KP2-E15).
    let narrative = lasting(&[(1, 6000, "FPL_MainFeature_Narrative"), (2, 6000, "FPL_MainFeature")]);
    let unclear = vec![ReviewReason::MultipleFeatures, ReviewReason::UnnamedCut];
    assert_eq!(asked(&found(&narrative, &[1], None, &cinema)), (vec![1, 2], 0.60, unclear));

    // Two labels of the cinema version: only their lengths can settle it.
    let twice = lasting(&[(1, 6000, "FPL_MainFeature"), (2, 6600, "FPL_MainFeature_R")]);
    let both = vec![ReviewReason::TitleAmbiguous, ReviewReason::MultipleFeatures];
    assert_eq!(asked(&found(&twice, &[], None, &cinema)), (vec![1, 2], 0.60, both));
    assert_eq!(asked(&found(&twice, &[], None, &versions(Cuts::Longest))), (vec![2], 0.90, vec![]));
}

#[test]
fn two_movies_on_one_disc_are_asked_about() {
    let disc = lasting(&[(1, 6000, ""), (2, 6600, "")]);
    // A second film can have an edition too, so a word such as Cut is not enough (KP2-E17).
    let another_film = [
        "Blue Door",
        "Red Door 2",
        "Red Door 2 (Extended Cut)",
        "Red Door II: Extended Cut",
        "Red Door 2 Extended Cut",
        "Red Door: Part Two (Unrated)",
        "The Red Door 2 (Extended Cut)",
        "Red Door: Revenge (Extended Cut)",
        "Red Door 2049 (Extended Cut)",
        "Red Door 4K (Extended Cut)",
        "Red Doors (Extended Cut)",
        // Each of the three signs of another film where the other two are missing.
        "Red Door ii extended cut",
        "Red Door Part Two Extended Cut",
        "Red Door [1982] - Revenge, Extended Cut",
        "Red Door No. 2 Extended Cut",
        // Words in front of the film's title that name no edition can make another film of it too.
        "Return to Red Door (Extended Cut)",
        "Beyond the Red Door: Unrated",
        "The Red Door (Extended Cut)",
    ];
    for cuts in [Cuts::Longest, Cuts::Cinema] {
        for second in another_film {
            let asked = found_as(&disc, "Red Door", &[(1, "Red Door"), (2, second)], None, &versions(cuts));
            assert_eq!((titles(&asked), asked.confidence), (vec![1, 2], 0.60), "{cuts:?} {second}");
            assert_eq!(asked.reviews, vec![ReviewReason::MultipleFeatures], "{cuts:?} {second}");
            assert_eq!((asked.left_out, asked.notes), (vec![], vec![]), "{cuts:?} {second}");
        }
    }
    for second in [
        "Red Door 1982 Theatrical Cut",
        "Red Door (1982) Theatrical Cut",
        "Red Door 20th Anniversary Edition",
        "Red Door (2-Disc Edition)",
        "Red Door 2-Disc Edition",
        "Red Door - Extended Cut",
        "Red Door: The Director's Cut",
        "Red Door (Extended Cut)",
        "red door - UNCUT",
        "Extended Red Door",
    ] {
        let listed = [(1, "Red Door"), (2, second)];
        let settled = found_as(&disc, "Red Door", &listed, None, &versions(Cuts::Longest));
        assert_eq!((titles(&settled), settled.confidence, settled.reviews), (vec![2], 0.98, vec![]), "{second}");
    }
}

#[test]
fn a_number_in_an_item_title_counts_movies_unless_it_counts_discs() {
    let versions = [
        "Red Door 2-Disc Edition",
        "Red Door 2\u{2013}disc Extended Edition",
        "Red Door 100 Minute Version",
        // Nothing tells "Returns" from "Ultimate", so this one stays a version.
        "Red Door Returns Extended Cut",
    ];
    let other_films = [
        "Red Door No. 2 Extended Cut",
        "Red Door Chapter IV Extended Cut",
        "Red Door - Extended Cut 3",
        "Red Door 2 Disc Edition",
        "Red Door 2-Discovery Edition",
        "Red Door 2 2-Disc Edition",
    ];
    let all = versions.iter().chain(&other_films).copied();
    let settled: Vec<&str> = all.filter(|item_title| names_a_version(item_title, "Red Door")).collect();
    assert_eq!(settled, versions);
}

#[test]
fn a_record_that_lists_two_movies_counts_under_the_labels_too() {
    // The record's titles do not match the scan, so the labels plan the disc. That it has two films is still known
    // (KP2-E18).
    let disc = lasting(&[(1, 6000, "FPL_MainFeature"), (2, 6600, "FPL_MainFeature_EXT")]);
    for cuts in [Cuts::Longest, Cuts::Cinema] {
        let two = [(98, "Red Door"), (99, "Blue Door")];
        let asked = found_as(&disc, "Red Door", &two, None, &versions(cuts));
        assert_eq!((asked.rule, titles(&asked)), (TitleRule::Labels, vec![1, 2]), "{cuts:?}");
        assert_eq!((asked.confidence, asked.reviews), (0.60, vec![ReviewReason::MultipleFeatures]), "{cuts:?}");
        let one = [(98, "Red Door"), (99, "Red Door (Extended Cut)")];
        let settled = found_as(&disc, "Red Door", &one, None, &versions(cuts));
        assert_eq!((settled.rule, settled.features.len()), (TitleRule::Labels, 1), "{cuts:?}");
        assert_eq!((settled.confidence, settled.reviews), (0.90, vec![]), "{cuts:?}");
    }
}

#[test]
fn a_record_without_the_movie_s_title_asks() {
    // Without it nobody can tell a version's item title from that of a second film.
    let disc = lasting(&[(1, 6000, ""), (2, 6600, "")]);
    let listed = [(1, "Red Door"), (2, "Red Door (Extended Cut)")];
    let asked = found_as(&disc, None::<&str>, &listed, None, &versions(Cuts::Longest));
    assert_eq!((titles(&asked), asked.confidence), (vec![1, 2], 0.60));
    assert_eq!(asked.reviews, vec![ReviewReason::MultipleFeatures, ReviewReason::UnnamedCut]);
}

#[test]
fn an_unlisted_cut_beside_two_main_movies_is_one_more_version() {
    let disc = lasting(&[(1, 6000, ""), (2, 6600, ""), (3, 6300, "FPL_MainFeature_UR")]);
    let listed = [(1, "Film"), (2, "Film (Extended Cut)")];
    let longest = found_as(&disc, "Film", &listed, None, &versions(Cuts::Longest));
    assert_eq!(longest.features, vec![feature(2, Some("Extended Cut"), false, &[])]);
    assert_eq!((longest.confidence, longest.reviews), (0.98, vec![]));
    let others = left_out(&[
        "title 1 is another version of title 2, and only the longest is kept",
        "title 3 is another version of title 2, and only the longest is kept",
    ]);
    assert_eq!(longest.notes, others);
    let cinema = found_as(&disc, "Film", &listed, None, &versions(Cuts::Cinema));
    assert_eq!((cinema.features, cinema.left_out.len()), (vec![feature(1, None, true, &[])], 2));
    assert_eq!((cinema.confidence, cinema.reviews), (0.98, vec![]));
    // Beside two films all three stay, and the unlisted cut still needs its name.
    let two = found_as(&disc, "Film", &[(1, "Film"), (2, "Other")], None, &versions(Cuts::Longest));
    assert_eq!((titles(&two), two.notes), (vec![1, 2, 3], unlisted(3, "FPL_MainFeature_UR")));
    assert_eq!(two.reviews, vec![ReviewReason::MultipleFeatures, ReviewReason::UnnamedCut]);
}

#[test]
fn the_version_that_stays_can_still_be_swapped_for_its_variant() {
    let mut disc = java_disc(&[
        (1, "FPL_MainFeature", &[ENG_AC3]),
        (2, "FPL_MainFeature_EXT", &[ENG_AC3]),
        (3, "FPL_MainFeature_EXT_Narrative", ENG_DESCRIBED),
    ]);
    for extended in [2, 3] {
        disc.titles.get_mut(&extended).expect("the title").seconds = Some(6600);
    }
    let answers = Answers { sound_for_blind: KeepOrLeave::Keep, ..versions(Cuts::Longest) };
    let swapped = found(&disc, &[], None, &answers);
    assert_eq!(swapped.features, vec![feature(3, Some("Extended Cut"), false, &[2])]);
    assert_eq!(swapped.left_out, vec![(1, Some(6000))]);
    assert_eq!(swapped.notes, left_out(&["title 1 is another version of title 3, and only the longest is kept"]));
}

#[test]
fn an_unnamed_version_that_stays_is_still_asked_about() {
    let disc = lasting(&[(1, 6600, "FPL_MainFeature_XYZ"), (2, 6000, "FPL_MainFeature")]);
    let longest = found(&disc, &[], None, &versions(Cuts::Longest));
    assert_eq!(longest.features, vec![feature(1, None, false, &[])]);
    assert_eq!((longest.confidence, longest.reviews), (0.60, vec![ReviewReason::UnnamedCut]));
    let cinema = found(&disc, &[], None, &versions(Cuts::Cinema));
    assert_eq!(cinema.features, bare_cut(2, &[]));
    assert_eq!((cinema.confidence, cinema.reviews), (0.90, vec![]));
}

#[test]
fn two_versions_of_one_length_are_asked_about() {
    let longest = versions(Cuts::Longest);
    let apart =
        |seconds: u32| lasting(&[(1, 6000, "FPL_MainFeature"), (2, 6000 + seconds, "FPL_MainFeature_EXT")]);
    assert_eq!(SAME_LENGTH_S, 5);
    let asked = found(&apart(5), &[], None, &longest);
    assert_eq!((titles(&asked), asked.confidence), (vec![1, 2], 0.60));
    assert_eq!((asked.reviews, asked.left_out), (vec![ReviewReason::MultipleFeatures], vec![]));
    let settled = found(&apart(6), &[], None, &longest);
    assert_eq!((titles(&settled), settled.confidence, settled.reviews), (vec![2], 0.90, vec![]));
    // A main movie without a length may be the longest one.
    let mut unknown = lasting(&[(1, 6000, ""), (2, 6600, "")]);
    unknown.titles.get_mut(&1).expect("title 1").seconds = None;
    let asked = found_as(&unknown, "Film", &[(1, "Film"), (2, "Film (Extended Cut)")], None, &longest);
    assert_eq!((titles(&asked), asked.reviews), (vec![1, 2], vec![ReviewReason::MultipleFeatures]));
}

#[test]
fn cinema_without_a_cinema_version_asks() {
    let disc = lasting(&[(1, 6000, "FPL_MainFeature_UR"), (2, 6600, "FPL_MainFeature_EXT")]);
    let asked = found(&disc, &[], None, &versions(Cuts::Cinema));
    assert_eq!((titles(&asked), asked.confidence), (vec![1, 2], 0.60));
    assert_eq!((asked.reviews, asked.notes), (vec![ReviewReason::MultipleFeatures], vec![]));
}

#[test]
fn a_shorter_version_is_found_by_its_clips() {
    let disc = by_clips(&["1,2,9"]);
    let both = vec![feature(1, None, true, &[]), feature(2, None, true, &[])];
    for (cuts, reason) in [(Cuts::Every, ReviewReason::UnnamedCut), (Cuts::Cinema, ReviewReason::MultipleFeatures)] {
        let planned = found(&disc, &[], None, &versions(cuts));
        assert_eq!(planned.features, both, "{cuts:?}");
        assert_eq!(planned.feature_seconds, vec![Some(6000), Some(4800)], "{cuts:?}");
        assert_eq!((planned.confidence, planned.reviews), (0.60, vec![reason]), "{cuts:?}");
        // It is no rival, so the longest title stays the only one of these.
        assert_eq!(planned.rivals, strings(&["1,2,3,4"]), "{cuts:?}");
        assert_eq!((planned.left_out, planned.notes), (vec![], vec![]), "{cuts:?}");
    }
    let longest = found(&disc, &[], None, &versions(Cuts::Longest));
    assert_eq!((longest.features, longest.left_out), (vec![feature(1, None, true, &[])], vec![(2, Some(4800))]));
    assert_eq!((longest.confidence, longest.reviews), (0.85, vec![]));
    assert_eq!(longest.notes, left_out(&["title 2 is another version of title 1, and only the longest is kept"]));

    let before = found(&disc, &[], None, &today());
    assert_eq!((before.features, before.left_out), (vec![feature(1, None, true, &[])], vec![]));
    assert_eq!((before.confidence, before.reviews, before.notes), (0.85, vec![], vec![]));
    let evidence = ["groups at least 45 minutes long: 2 of 2", "rival group 1,2,3,4: title 1 (its only title)"];
    assert_eq!(before.evidence, strings(&evidence));

    // Beside two rivals, which are asked about as today, the version is held against the longest title.
    let rivals = structure_disc(&[
        (1, "1:20:00", "16", "1,2,9", &[ENG_AC3]),
        (2, "1:35:00", "16", "5,6", &[ENG_AC3]),
        (3, "1:40:00", "16", "1,2,3,4", &[ENG_AC3]),
    ]);
    let longest = found(&rivals, &[], None, &versions(Cuts::Longest));
    assert_eq!((titles(&longest), longest.reviews), (vec![2, 3], vec![ReviewReason::MultipleFeatures]));
    assert_eq!(longest.notes, left_out(&["title 1 is another version of title 3, and only the longest is kept"]));
}

#[test]
fn a_version_stands_after_the_rivals_and_adds_its_reason() {
    let disc = structure_disc(&[
        (1, "1:20:00", "16", "1,2,9", &[ENG_AC3]),
        (2, "1:35:00", "16", "5,6", &[ENG_AC3]),
        (3, "1:40:00", "16", "1,2,3,4", &[ENG_AC3]),
    ]);
    let every = found(&disc, &[], None, &versions(Cuts::Every));
    let both = vec![ReviewReason::MultipleFeatures, ReviewReason::UnnamedCut];
    assert_eq!((titles(&every), every.confidence, every.reviews), (vec![2, 3, 1], 0.60, both));
    assert_eq!(every.rivals, strings(&["5,6", "1,2,3,4"]));
    let cinema = found(&disc, &[], None, &versions(Cuts::Cinema));
    let one = vec![ReviewReason::MultipleFeatures];
    assert_eq!((titles(&cinema), cinema.confidence, cinema.reviews), (vec![2, 3, 1], 0.60, one));
}

/// 100 minutes (title 1), and a version of 80 minutes in two titles (2 and 3) of which neither has the other's sound.
fn unclear_version() -> Disc {
    structure_disc(&[
        (1, "1:40:00", "16", "1,2,3,4", &[ENG_AC3]),
        (2, "1:20:00", "16", "1,2,9", &[ENG_AC3]),
        (3, "1:20:00", "16", "1,2,9", &[SPA_AC3]),
    ])
}

#[test]
fn a_planned_version_with_two_titles_is_ambiguous_as_a_rival_is() {
    let planned = found(&unclear_version(), &[], None, &versions(Cuts::Every));
    let unclear = Feature { unpicked: vec![3], ..feature(2, None, true, &[3]) };
    assert_eq!((planned.candidates(), planned.features), (3, vec![feature(1, None, true, &[]), unclear]));
    assert_eq!(planned.reviews, vec![ReviewReason::TitleAmbiguous, ReviewReason::UnnamedCut]);
}

#[test]
fn a_version_with_two_titles_that_is_left_out_asks_nothing() {
    let longest = found(&unclear_version(), &[], None, &versions(Cuts::Longest));
    assert_eq!((longest.confidence, longest.reviews), (0.85, vec![]));
    assert_eq!((longest.features, longest.left_out), (vec![feature(1, None, true, &[])], vec![(2, Some(4800))]));
}

#[test]
fn too_many_versions_are_decoys() {
    let maps = ["1,2,10", "1,2,11", "1,2,12", "1,2,13", "1,2,14"];
    let decoys = "5 shorter titles share clips with title 1, too many to be versions of the movie";
    for (cuts, confidence, reviews) in [
        (Cuts::Every, 0.60, vec![ReviewReason::MultipleFeatures]),
        (Cuts::Cinema, 0.60, vec![ReviewReason::MultipleFeatures]),
        (Cuts::Longest, 0.85, vec![]),
    ] {
        let five = found(&by_clips(&maps), &[], None, &versions(cuts));
        assert_eq!((titles(&five), &five.left_out[..]), (vec![1], &[][..]), "{cuts:?}");
        assert_eq!((five.confidence, five.reviews, five.notes), (confidence, reviews, left_out(&[decoys])), "{cuts:?}");
    }
    // Four are planned, also where the setting only says that an unsure disc is copied. With the longest title they
    // are more than the setting allows, so the disc is copied whole.
    let four = by_clips(&maps[..4]);
    for direct_candidates_max in [4, 0] {
        let settings = Settings { direct_candidates_max, ..Settings::default() };
        let answers = versions(Cuts::Every);
        let planned = by_structure_as_movie(&four, &groups_of(&four, &settings), &settings, &answers);
        assert_eq!(titles(&planned), vec![1, 2, 3, 4, 5], "{direct_candidates_max}");
        assert_eq!((planned.reviews, planned.notes), (vec![ReviewReason::UnnamedCut], vec![]));
        let mode = crate::plan::mode(crate::plan::Kind::Movie, 0.60, planned.features.len(), &settings);
        assert_eq!(mode, crate::plan::Mode::Copy);
    }
    let settings = Settings { direct_candidates_max: 3, ..Settings::default() };
    let planned = by_structure_as_movie(&four, &groups_of(&four, &settings), &settings, &versions(Cuts::Every));
    assert_eq!((titles(&planned), planned.notes.len()), (vec![1], 1));
}

#[test]
fn a_long_title_with_other_clips_gets_a_note() {
    let mut disc = by_clips(&["9"]);
    let extra = "title 2 is 80 minutes long but shares too few clips with title 1 to be a version, so it counts as an \
                 extra";
    for (cuts, notes) in [(Cuts::Every, vec![extra]), (Cuts::Longest, vec![]), (Cuts::Cinema, vec![])] {
        let one = found(&disc, &[], None, &versions(cuts));
        assert_eq!((titles(&one), one.confidence, one.reviews), (vec![1], 0.85, vec![]), "{cuts:?}");
        assert_eq!((one.notes, one.left_out), (left_out(&notes), vec![]), "{cuts:?}");
    }
    disc.is_dvd = true;
    assert_eq!(found(&disc, &[], None, &versions(Cuts::Every)).notes, vec![]);
}

#[test]
fn one_clip_of_the_longest_title_gets_a_note_with_every_answer() {
    let disc = by_clips(&["2"]);
    for cuts in [Cuts::Every, Cuts::Longest, Cuts::Cinema] {
        let one = found(&disc, &[], None, &versions(cuts));
        assert_eq!((titles(&one), one.confidence, one.reviews), (vec![1], 0.85, vec![]), "{cuts:?}");
        let part = left_out(&["title 2 is one clip of title 1, so it is no version of its own"]);
        assert_eq!((one.notes, one.left_out), (part, vec![]), "{cuts:?}");
    }
    assert_eq!(found(&disc, &[], None, &today()).notes, vec![]);
}

#[test]
fn a_version_left_out_names_the_sound_that_goes_with_it() {
    let disc = structure_disc(&[
        (1, "1:40:00", "16", "1,2,3,4", &[ENG_AC3]),
        (2, "1:20:00", "16", "1,2,9", &[ENG_AC3, JPN_AC3]),
    ]);
    let longest = |sound_languages| Answers { sound_languages, ..versions(Cuts::Longest) };
    let only = "title 2 is another version of title 1, and only the longest is kept";
    let with_sound = format!("{only}; its Japanese sound goes with it");
    assert_eq!(found(&disc, &[], None, &longest(SoundLanguages::Every)).notes, left_out(&[&with_sound]));
    // Sound that is not wanted is not missed.
    assert_eq!(found(&disc, &[], None, &longest(list(&["eng"]))).notes, left_out(&[only]));
    // So too where names settle it.
    let labels = java_disc(&[(1, "FPL_MainFeature", &[ENG_AC3]), (2, "FPL_MainFeature_EXT", &[ENG_AC3, JPN_AC3])]);
    let cinema = Answers { sound_languages: SoundLanguages::Every, ..versions(Cuts::Cinema) };
    let only = "title 2 is another version of title 1, and only the cinema version is kept; its Japanese sound goes \
                with it";
    assert_eq!(found(&labels, &[], None, &cinema).notes, left_out(&[only]));
}

/// A group that plays these clips, its map cut short by MakeMKV or not.
fn playing(segments: &[i64], truncated: bool) -> Group {
    Group {
        key: String::new(),
        segment_map: String::new(),
        segments: segments.to_vec(),
        titles: vec![1],
        seconds: 6000,
        truncated,
    }
}

#[test]
fn the_share_of_clips_decides() {
    let longest = playing(&(1..=20).collect::<Vec<i64>>(), false);
    let with_common = |common: i64| -> Vec<i64> { (1..=common).chain(100..116 - common).collect() };
    assert_eq!((VERSION_SHARE_MIN, with_common(4).len(), with_common(3).len()), (0.25, 16, 16));
    for (segments, truncated, expected) in [
        (with_common(4), false, Shorter::Version),
        (with_common(3), false, Shorter::Other),
        (vec![1, 2, 3], false, Shorter::Version),
        (vec![1], false, Shorter::PartOfTheFilm),
        (vec![1], true, Shorter::Other),
        (vec![100], false, Shorter::Other),
        (vec![], false, Shorter::Other),
        // Each clip counts once: one of five, and one of one.
        (vec![1, 1, 1, 100, 101, 102, 103], false, Shorter::Other),
        (vec![1, 1], false, Shorter::PartOfTheFilm),
    ] {
        assert_eq!(shorter(&playing(&segments, truncated), &longest, false), expected, "{segments:?} {truncated}");
    }
}

#[test]
fn a_dvd_has_no_version_by_structure() {
    let longest = playing(&[1, 2, 3, 4], false);
    for segments in [&[1, 2, 9][..], &[1, 2, 3], &[1]] {
        assert_eq!(shorter(&playing(segments, false), &longest, true), Shorter::Other, "{segments:?}");
    }
    let mut disc = by_clips(&["1,2,9", "2"]);
    disc.is_dvd = true;
    let before = found(&disc, &[], None, &today());
    assert_eq!(titles(&before), vec![1]);
    for cuts in [Cuts::Every, Cuts::Longest, Cuts::Cinema] {
        assert_eq!(found(&disc, &[], None, &versions(cuts)), before, "{cuts:?}");
    }
}

#[test]
fn episodes_played_in_a_row_are_no_versions() {
    // Title 1 plays titles 2 and 3 in a row, so rule 3.1 calls the disc TV. Where that answer is taken back, since
    // someone calls the disc a movie, the two are pieces of title 1. Title 4 has a clip of its own.
    let disc = structure_disc(&[
        (1, "1:50:00", "16", "1,2,3,4", &[ENG_AC3]),
        (2, "0:55:00", "8", "1,2", &[ENG_AC3]),
        (3, "0:55:00", "8", "3,4", &[ENG_AC3]),
        (4, "1:20:00", "8", "1,2,3,9", &[ENG_AC3]),
    ]);
    let (settings, every) = (Settings::default(), versions(Cuts::Every));
    let groups = groups_of(&disc, &settings);
    assert_eq!(by_structure(&disc, &groups, &settings, &every), StructureOutcome::PlayAll { group: 0 });
    let movie = by_structure_as_movie(&disc, &groups, &settings, &every);
    assert_eq!((titles(&movie), movie.reviews), (vec![1, 4], vec![ReviewReason::UnnamedCut]));
    let played = [
        "title 2 is played whole by title 1, as one of several in a row, so it is no version of its own",
        "title 3 is played whole by title 1, as one of several in a row, so it is no version of its own",
    ];
    assert_eq!(movie.notes, left_out(&played));
    // Without title 4 the plan is today's, but for the notes.
    let episodes = &groups[..3];
    let movie = by_structure_as_movie(&disc, episodes, &settings, &every);
    let before = by_structure_as_movie(&disc, episodes, &settings, &today());
    assert_eq!(MoviePlan { notes: vec![], ..movie }, before);
}

#[test]
fn two_titles_that_play_episodes_in_a_row_make_no_versions() {
    // Title 1 plays the first two episodes and title 2 all four, so every other title is a piece of title 2.
    let disc = structure_disc(&[
        (1, "1:50:00", "16", "1,2,3,4", &[ENG_AC3]),
        (2, "3:40:00", "32", "1,2,3,4,5,6,7,8", &[ENG_AC3]),
        (3, "0:55:00", "8", "1,2", &[ENG_AC3]),
        (4, "0:55:00", "8", "3,4", &[ENG_AC3]),
        (5, "0:55:00", "8", "5,6", &[ENG_AC3]),
        (6, "0:55:00", "8", "7,8", &[ENG_AC3]),
    ]);
    let (settings, every) = (Settings::default(), versions(Cuts::Every));
    let movie = by_structure_as_movie(&disc, &groups_of(&disc, &settings), &settings, &every);
    assert_eq!((titles(&movie), movie.confidence, movie.reviews), (vec![2], 0.85, vec![]));
    let played = |title: u32| {
        format!("title {title} is played whole by title 2, as one of several in a row, so it is no version of its own")
    };
    let details: Vec<String> = movie.notes.into_iter().map(|noted| noted.detail).collect();
    assert_eq!(details, [1, 3, 4, 5, 6].map(played));
}

#[test]
fn the_order_of_the_titles_makes_no_piece_a_version() {
    // The disc of the test above with its titles in another order: first the numbers of the title with the first two
    // episodes and of the one with all four, then those of the episodes.
    for (half, whole, episodes) in [(2, 1, [3, 4, 5, 6]), (6, 5, [1, 2, 3, 4]), (5, 6, [4, 3, 2, 1])] {
        let disc = structure_disc(&[
            (half, "1:50:00", "16", "1,2,3,4", &[ENG_AC3]),
            (whole, "3:40:00", "32", "1,2,3,4,5,6,7,8", &[ENG_AC3]),
            (episodes[0], "0:55:00", "8", "1,2", &[ENG_AC3]),
            (episodes[1], "0:55:00", "8", "3,4", &[ENG_AC3]),
            (episodes[2], "0:55:00", "8", "5,6", &[ENG_AC3]),
            (episodes[3], "0:55:00", "8", "7,8", &[ENG_AC3]),
        ]);
        for cuts in [Cuts::Every, Cuts::Longest, Cuts::Cinema] {
            let movie = called_a_movie(&disc, cuts);
            let planned = (titles(&movie), movie.confidence, movie.reviews, movie.left_out);
            assert_eq!(planned, (vec![whole], 0.85, vec![], vec![]), "{whole} {cuts:?}");
            assert_eq!(movie.notes.len(), 5, "{whole} {cuts:?}");
        }
    }
}

/// Asserts what each answer makes of a disc that someone calls a movie and that has two versions of it: title
/// `shorter`, 100 minutes long, and title `longest`.
fn assert_two_versions(disc: &Disc, shorter: u32, longest: u32) {
    for (cuts, reason) in [(Cuts::Every, ReviewReason::UnnamedCut), (Cuts::Cinema, ReviewReason::MultipleFeatures)] {
        let both = called_a_movie(disc, cuts);
        assert_eq!((titles(&both), both.notes), (vec![longest, shorter], vec![]), "{cuts:?}");
        assert_eq!((both.confidence, both.reviews, both.left_out), (0.60, vec![reason], vec![]), "{cuts:?}");
    }
    let one = called_a_movie(disc, Cuts::Longest);
    assert_eq!((titles(&one), one.notes), (vec![longest], vec![]));
    assert_eq!((one.confidence, one.reviews, one.left_out), (0.85, vec![], vec![(shorter, Some(6000))]));
}

#[test]
fn a_play_all_of_extras_makes_no_version_a_piece() {
    // Two featurettes of 20 minutes, and a title that plays them in a row (KP2-E21).
    for (film, longer, extras) in [(1, 2, [3, 4, 5]), (5, 4, [1, 2, 3])] {
        let disc = structure_disc(&[
            (film, "1:40:00", "16", "1,2,3", &[ENG_AC3]),
            (longer, "1:55:00", "16", "1,2,3,4", &[ENG_AC3]),
            (extras[0], "0:20:00", "4", "10", &[ENG_AC3]),
            (extras[1], "0:20:00", "4", "11", &[ENG_AC3]),
            (extras[2], "0:40:00", "8", "10,11", &[ENG_AC3]),
        ]);
        assert_two_versions(&disc, film, longer);
    }
}

#[test]
fn a_play_all_inside_the_longest_title_makes_no_version_a_piece() {
    // Titles 3 and 4 are the longest title's last two clips, and title 5 plays them in a row. The longest title itself
    // is more than that, so it is no play-all, and title 1 is a version (KP2-E21).
    let disc = structure_disc(&[
        (1, "1:40:00", "16", "1,2,3", &[ENG_AC3]),
        (2, "2:20:00", "16", "1,2,3,4,5,6", &[ENG_AC3]),
        (3, "0:15:00", "4", "5", &[ENG_AC3]),
        (4, "0:15:00", "4", "6", &[ENG_AC3]),
        (5, "0:30:00", "8", "5,6", &[ENG_AC3]),
    ]);
    assert_two_versions(&disc, 1, 2);
}
