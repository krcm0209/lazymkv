//! Tests of the film rules over the user's answers (the what-to-keep design, parts 5.3 and 9.4): the variants of a cut.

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

/// The film rules in the planner's order: the title rule before the film is known, then with its original language each
/// cut's variant and the notes. TheDiscDB names the titles of `listed` as its main movies, the first as "Film".
fn found(disc: &Disc, listed: &[u32], original: Option<&str>, answers: &Answers) -> MoviePlan {
    let settings = Settings::default();
    let groups = groups_of(disc, &settings);
    let items: Vec<&str> = ["Film", "Film (Japanese Version)"].into_iter().take(listed.len()).collect();
    let database = record(Some("Film"), &items);
    let matches: BTreeMap<u32, u32> = (0..).zip(listed.iter().copied()).collect();
    let outcome =
        movie_plan(disc, Some(&database), &matches, &groups, &wanted_languages(None), &settings, answers);
    let StructureOutcome::Plan(mut found) = outcome else { panic!("the rules give a plan") };
    let (work, candidates) = (wanted_languages(original), candidates_of(&groups));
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
