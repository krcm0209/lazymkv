//! Every reason why today's rules leave a title of a disc out, with the user's choice it belongs to, or why it is no
//! matter of taste (the what-to-keep design, part 5.3). The title rules have no type of reasons as `AudioDrop` and
//! `SubtitleDrop` are, so the rows are this table, which a test runs on made-up discs.

use super::{Governs, Key};

/// One row of the design's part 5.3: a title, a track or a stream that is left out, and by which rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleRow {
    /// Shorter than `minlength_s`: MakeMKV does not list it.
    TooShortToList,
    /// MakeMKV's `MSG:3309`: equal to a title it lists already.
    ListedBefore,
    /// MakeMKV's `MSG:4047`: a track that turned out empty.
    EmptyTrack,
    /// The candidate filter's `is_menu_loop`.
    MenuLoop,
    /// MakeMKV gives the title no length.
    NoLength,
    /// `by_database`: an item that is not a main movie, or a title without an item.
    NotTheMainMovie,
    /// `by_labels`: a title without a label, once one title has one.
    WithoutLabel,
    /// `by_labels`: the `_Narrative` variant of a cut.
    NarrativeVariant,
    /// `by_labels`: a cut's variant made for another language.
    OtherLanguageVariant,
    /// A title that only plays other titles in a row.
    PlaysOthers,
    /// Rule 3.2: too short to be the film.
    TooShortForAFilm,
    /// Rule 3.3: more than 10% shorter than the longest, and it shares segments with the film.
    ShorterVersion,
    /// Rule 3.3: more than 10% shorter than the longest, with segments of its own.
    ShorterTitle,
    /// Rule 3.3: more than 10% shorter than the longest, and only one clip of it.
    PartOfTheFilm,
    /// Rule 3.4: a second playlist of the same segments.
    SamePicture,
    /// Another cut that is found. Today every one is kept.
    AnotherCut,
    /// A TV title suggested as not wanted (`tv::LeftOut`; its play-all is `PlaysOthers`).
    UnlikeTheEpisodes,
    /// `by_discdb`: a title whose item is no episode, or a title without an item.
    NotAnEpisode,
    /// `unmapped`: outside 15 to 120 minutes.
    NotOfEpisodeLength,
    /// A title the user ignored, or left out of a remembered or assigned list.
    TheUsersWord,
    /// `fallen_back`: after the first `direct_candidates_max` titles.
    AfterTheLimit,
    /// The 3D picture.
    Picture3d,
}

impl TitleRow {
    /// Every row, in the order of the design's part 5.3.
    pub const ALL: [TitleRow; 22] = [
        TitleRow::TooShortToList,
        TitleRow::ListedBefore,
        TitleRow::EmptyTrack,
        TitleRow::MenuLoop,
        TitleRow::NoLength,
        TitleRow::NotTheMainMovie,
        TitleRow::WithoutLabel,
        TitleRow::NarrativeVariant,
        TitleRow::OtherLanguageVariant,
        TitleRow::PlaysOthers,
        TitleRow::TooShortForAFilm,
        TitleRow::ShorterVersion,
        TitleRow::ShorterTitle,
        TitleRow::PartOfTheFilm,
        TitleRow::SamePicture,
        TitleRow::AnotherCut,
        TitleRow::UnlikeTheEpisodes,
        TitleRow::NotAnEpisode,
        TitleRow::NotOfEpisodeLength,
        TitleRow::TheUsersWord,
        TitleRow::AfterTheLimit,
        TitleRow::Picture3d,
    ];

    /// The user's choices behind this row, or why it is no matter of taste. The what-to-keep design, part 5.3.
    pub fn choice(self) -> Governs {
        match self {
            TitleRow::TooShortToList => {
                Governs::Fact("a technical setting. The questions say that such clips are not seen")
            }
            TitleRow::ListedBefore => Governs::Fact("a repeat"),
            TitleRow::EmptyTrack => Governs::Fact("an empty track"),
            TitleRow::MenuLoop => Governs::Fact("a menu loop"),
            TitleRow::NoLength => Governs::Fact("it cannot be judged or checked"),
            TitleRow::NotTheMainMovie => Governs::Choice(&[Key::Extras]),
            TitleRow::WithoutLabel => Governs::Choice(&[Key::Extras]),
            TitleRow::NarrativeVariant => Governs::Choice(&[Key::SoundForBlind]),
            TitleRow::OtherLanguageVariant => Governs::Choice(&[Key::SoundLanguages]),
            TitleRow::PlaysOthers => Governs::Fact("it repeats them"),
            TitleRow::TooShortForAFilm => Governs::Choice(&[Key::Extras]),
            TitleRow::ShorterVersion => Governs::Choice(&[Key::Cuts]),
            TitleRow::ShorterTitle => Governs::Choice(&[Key::Extras]),
            TitleRow::PartOfTheFilm => Governs::Fact("one clip of the movie, which its own title plays too"),
            TitleRow::SamePicture => Governs::Fact("the same picture again"),
            TitleRow::AnotherCut => Governs::Choice(&[Key::Cuts]),
            TitleRow::UnlikeTheEpisodes => Governs::Choice(&[Key::Extras]),
            TitleRow::NotAnEpisode => Governs::Choice(&[Key::Extras]),
            TitleRow::NotOfEpisodeLength => Governs::Choice(&[Key::Extras]),
            TitleRow::TheUsersWord => Governs::Fact("the user's answer for this very disc"),
            TitleRow::AfterTheLimit => Governs::Fact(
                "an emergency limit. The job is held, and a note names the titles that were not ripped",
            ),
            TitleRow::Picture3d => Governs::Choice(&[Key::Picture3d]),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use serde_json::{json, Value};

    use super::*;
    use crate::disc::{Disc, StreamKind};
    use crate::keep::{Answers, KeepOrLeave};
    use crate::lang::wanted_languages;
    use crate::lookup::discdb::{match_titles, DiscDbRecord};
    use crate::lookup::tmdb::{TmdbIdentity, TmdbKind};
    use crate::lookup::LookupInputs;
    use crate::plan::fixtures::{disc_of, ENG_AC3, SPA_AC3, VIDEO};
    use crate::plan::kind::{candidate_filter, episode_length_groups, groups, is_menu_loop, Group};
    use crate::plan::movie::{by_database, by_labels, by_structure_as_movie, parse_label};
    use crate::plan::movie::{LibraryFacts, MoviePlan, Suffix};
    use crate::plan::{fallen_back, plan, plan_with, tv, PlanInputs, PlannedRole};
    use crate::remembered::{Overrides, TitleOverrideEntry, TitleRole};
    use crate::settings::Settings;
    use crate::testsupport::{scan_text, scan_text_with_messages};
    use crate::tracks::audio::AudioDecision;
    use crate::tracks::layout::layout;
    use crate::tracks::subtitle::{SubtitleCase, SubtitleDecision};

    /// A made-up title: its length (empty for none), segment map, comment and audio streams.
    type Made<'a> = (&'a str, &'a str, &'a str, &'a [&'a [(u32, &'a str)]]);

    const ENG: &[&[(u32, &str)]] = &[ENG_AC3];
    const SPA: &[&[(u32, &str)]] = &[SPA_AC3];

    /// A made-up Blu-ray whose title `n`, counted from 1, has playlist `0000n.mpls`, four chapters and `n` GB. A title
    /// without a length has no chapters either, since with them it would be a menu loop.
    fn made(java: bool, rows: &[Made<'_>]) -> Disc {
        let playlists: Vec<String> = (1..=rows.len()).map(|number| format!("{number:05}.mpls")).collect();
        let sizes: Vec<String> = (1..=rows.len()).map(|number| format!("{number}000000000")).collect();
        let attrs: Vec<Vec<(u32, &str)>> = rows
            .iter()
            .zip(playlists.iter().zip(&sizes))
            .map(|(&(duration, segments, comment, _), (playlist, size))| {
                let mut list = vec![(11, size.as_str()), (16, playlist.as_str()), (26, segments)];
                if !duration.is_empty() {
                    list.extend([(8, "4"), (9, duration)]);
                }
                if !comment.is_empty() {
                    list.push((49, comment));
                }
                list
            })
            .collect();
        let streams: Vec<Vec<(u32, &[(u32, &str)])>> = rows
            .iter()
            .map(|row| {
                let mut list: Vec<(u32, &[(u32, &str)])> = vec![(0, VIDEO)];
                list.extend((1u32..).zip(row.3.iter().copied()));
                list
            })
            .collect();
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = (1u32..)
            .zip(attrs.iter().zip(&streams))
            .map(|(number, (attrs, streams))| (number, attrs.as_slice(), streams.as_slice()))
            .collect();
        disc_of(&scan_text_with_messages("1.18.2", java, &[(1, "Blu-ray disc")], &titles))
    }

    fn grouped(disc: &Disc) -> Vec<Group> {
        groups(disc, &candidate_filter(disc, &Settings::default()))
    }

    fn candidates(disc: &Disc) -> BTreeSet<u32> {
        candidate_filter(disc, &Settings::default()).into_iter().collect()
    }

    fn today() -> Answers {
        Answers::before_choices(&Settings::default())
    }

    fn structure(disc: &Disc) -> MoviePlan {
        by_structure_as_movie(disc, &grouped(disc), &Settings::default(), &today())
    }

    fn labelled(disc: &Disc) -> MoviePlan {
        by_labels(disc, &wanted_languages(None), &candidates(disc), &today()).expect("the disc has a label")
    }

    fn chosen(plan: &MoviePlan) -> Vec<u32> {
        plan.features.iter().map(|feature| feature.title).collect()
    }

    /// A TheDiscDB record of `disc`'s first titles, one per item type given.
    fn record(disc: &Disc, types: &[&str]) -> (DiscDbRecord, BTreeMap<u32, u32>) {
        let titles: Vec<Value> = disc
            .titles
            .values()
            .zip(types)
            .map(|(title, item_type)| {
                let seconds = title.seconds.unwrap_or(0);
                let duration = format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60);
                json!({"index": title.number, "source_file": title.source_file, "segment_map": title.segment_map,
                    "duration": duration, "size": title.size,
                    "item": {"title": "Item", "type": item_type, "season": "1", "episode": "1"}})
            })
            .collect();
        let record: DiscDbRecord = serde_json::from_value(json!({ "titles": titles })).unwrap();
        let matches = match_titles(&record, disc);
        assert_eq!(matches.len(), types.len(), "every item matches its title");
        (record, matches)
    }

    fn planned(disc: &Disc, overrides: Option<&Overrides>) -> crate::plan::Plan {
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        plan(&PlanInputs {
            disc,
            fingerprint: None,
            disc_id: None,
            lookups: LookupInputs::default(),
            remembered: None,
            overrides,
            earlier: None,
            sessions: &[],
            library: &library,
            settings: &settings,
        })
        .expect("the disc has titles")
    }

    /// Titles 43:20 long, one per picture height: the disc of `tv`'s test for `LeftOut::Picture`.
    fn pictures(heights: &[u32]) -> Disc {
        let sizes: Vec<String> = heights.iter().map(|height| format!("{}x{height}", height / 9 * 16)).collect();
        let video: Vec<[(u32, &str); 3]> =
            sizes.iter().map(|size| [(1, "Video"), (5, "V_MPEG2"), (19, size.as_str())]).collect();
        let streams: Vec<[(u32, &[(u32, &str)]); 1]> = video.iter().map(|video| [(0, video.as_slice())]).collect();
        let attrs: &[(u32, &str)] = &[(9, "0:43:20")];
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            (0u32..).zip(&streams).map(|(number, streams)| (number, attrs, streams.as_slice())).collect();
        disc_of(&scan_text(&[(1, "Blu-ray disc")], &titles))
    }

    /// Whether title 2 of `disc` is left out by rule 3, and not merely held beside a chosen title of its group.
    fn second_is_left_out(disc: &Disc) -> bool {
        let found = structure(disc);
        chosen(&found) == [1] && found.features[0].siblings.is_empty()
    }

    #[test]
    fn every_title_row_leaves_its_title_out() {
        for row in TitleRow::ALL {
            match row {
                // MakeMKV lists no such title or track, so there is no disc to make up.
                TitleRow::TooShortToList | TitleRow::ListedBefore | TitleRow::EmptyTrack => {
                    assert!(matches!(row.choice(), Governs::Fact(why) if !why.is_empty()), "{row:?}");
                }
                TitleRow::MenuLoop => {
                    let disc = made(false, &[("1:40:00", "1,1,1,1,1,1,1,1", "", &[])]);
                    assert_eq!(candidate_filter(&disc, &Settings::default()), Vec::<u32>::new(), "{row:?}");
                }
                TitleRow::NoLength => {
                    let disc = made(false, &[("", "1", "", ENG)]);
                    assert!(!is_menu_loop(disc.title(1).expect("title 1")), "{row:?}");
                    assert_eq!(candidate_filter(&disc, &Settings::default()), Vec::<u32>::new(), "{row:?}");
                }
                TitleRow::NotTheMainMovie => {
                    let disc = made(false, &[("1:40:00", "1", "", ENG), ("1:20:00", "2", "", ENG)]);
                    let (record, matches) = record(&disc, &["MainMovie", "Extra"]);
                    let wanted = wanted_languages(None);
                    let found =
                        by_database(&record, &matches, &disc, &grouped(&disc), &wanted, &candidates(&disc), &today());
                    assert_eq!(chosen(&found.expect("the record names a main movie")), [1], "{row:?}");
                }
                TitleRow::WithoutLabel => {
                    let disc = made(true, &[("1:40:00", "1", "FPL_MainFeature", ENG), ("1:20:00", "2", "", ENG)]);
                    let found = labelled(&disc);
                    assert_eq!(chosen(&found), [1], "{row:?}");
                    assert!(found.features[0].siblings.is_empty(), "{row:?}");
                }
                TitleRow::NarrativeVariant => {
                    let label = parse_label(2, "FPL_MainFeature_Narrative").expect("a label");
                    assert_eq!(label.suffix, Suffix::Narrative, "{row:?}");
                    let disc = made(
                        true,
                        &[
                            ("1:40:00", "1", "FPL_MainFeature", ENG),
                            ("1:40:00", "2", "FPL_MainFeature_Narrative", ENG),
                        ],
                    );
                    let found = labelled(&disc);
                    assert_eq!(chosen(&found), [1], "{row:?}");
                    assert!(found.features[0].siblings.is_empty(), "{row:?}");
                }
                TitleRow::OtherLanguageVariant => {
                    let disc = made(
                        true,
                        &[("1:40:00", "1", "FPL_MainFeature_SPA", SPA), ("1:40:00", "2", "FPL_MainFeature", ENG)],
                    );
                    let found = labelled(&disc);
                    assert_eq!(chosen(&found), [2], "{row:?}");
                    assert_eq!(found.features[0].siblings, [1], "{row:?}");
                }
                TitleRow::PlaysOthers => {
                    let disc = made(
                        false,
                        &[("0:22:00", "1", "", ENG), ("0:23:00", "2", "", ENG), ("0:45:00", "1,2", "", ENG)],
                    );
                    let (rest, dropped) = tv::without_play_all(&grouped(&disc), disc.is_dvd);
                    assert_eq!((rest.len(), dropped), (2, vec![3]), "{row:?}");
                }
                TitleRow::TooShortForAFilm => {
                    let disc = made(false, &[("1:40:00", "1", "", ENG), ("0:30:00", "2", "", ENG)]);
                    assert!(second_is_left_out(&disc), "{row:?}");
                    // Rule 3.3 would leave it out too, so the evidence shows that rule 3.2 did.
                    assert_eq!(structure(&disc).evidence[0], "groups at least 45 minutes long: 1 of 2", "{row:?}");
                }
                TitleRow::ShorterVersion => {
                    let disc = made(false, &[("1:40:00", "1,2,3,4", "", ENG), ("1:20:00", "1,2,9", "", ENG)]);
                    assert!(second_is_left_out(&disc), "{row:?}");
                }
                TitleRow::ShorterTitle => {
                    let disc = made(false, &[("1:40:00", "1,2,3,4", "", ENG), ("1:20:00", "9", "", ENG)]);
                    assert!(second_is_left_out(&disc), "{row:?}");
                }
                TitleRow::PartOfTheFilm => {
                    let disc = made(false, &[("1:40:00", "1,2", "", ENG), ("1:20:00", "2", "", ENG)]);
                    assert!(second_is_left_out(&disc), "{row:?}");
                }
                TitleRow::SamePicture => {
                    let disc = made(false, &[("1:40:00", "1", "", ENG), ("1:40:00", "1", "", ENG)]);
                    let found = structure(&disc);
                    assert_eq!(chosen(&found), [1], "{row:?}");
                    assert_eq!(found.features[0].siblings, [2], "{row:?}");
                }
                // Today both versions stay.
                TitleRow::AnotherCut => {
                    let disc = made(
                        true,
                        &[("1:40:00", "1", "FPL_MainFeature", ENG), ("1:50:00", "2", "FPL_MainFeature_EXT", ENG)],
                    );
                    assert_eq!(chosen(&labelled(&disc)), [1, 2], "{row:?}");
                }
                TitleRow::UnlikeTheEpisodes => {
                    let disc = pictures(&[1080, 2160, 2160, 2160]);
                    let found = groups(&disc, &[0, 1, 2, 3]);
                    let refs: Vec<&Group> = found.iter().collect();
                    let marked = tv::left_out_by_picture(&refs, &disc, tv::LeaveOut::Height);
                    assert_eq!(marked, [(0, tv::LeftOut::Picture)], "{row:?}");
                    assert_eq!(marked[0].1.choice(), row.choice(), "{row:?}");
                }
                TitleRow::NotAnEpisode => {
                    let disc = made(false, &[("0:43:00", "1", "", ENG), ("0:30:00", "2", "", ENG)]);
                    let (record, matches) = record(&disc, &["Episode", "Extra"]);
                    let found = tv::by_discdb(&record, &matches, &grouped(&disc), disc.is_dvd)
                        .expect("the record names an episode");
                    let titles: Vec<u32> = found.episodes.iter().map(|episode| episode.title).collect();
                    assert_eq!(titles, [1], "{row:?}");
                }
                TitleRow::NotOfEpisodeLength => {
                    let disc = made(false, &[("0:40:00", "1", "", ENG), ("0:10:00", "2", "", ENG)]);
                    let found = grouped(&disc);
                    assert_eq!(found.len(), 2, "{row:?}");
                    let episodes: Vec<&[u32]> =
                        episode_length_groups(&found).iter().map(|group| group.titles.as_slice()).collect();
                    assert_eq!(episodes, [&[1u32][..]], "{row:?}");
                }
                TitleRow::TheUsersWord => {
                    let disc = made(false, &[("1:40:00", "1", "", ENG), ("1:40:00", "2", "", ENG)]);
                    let overrides = Overrides {
                        titles: vec![
                            TitleOverrideEntry { title: 1, role: TitleRole::Feature },
                            TitleOverrideEntry { title: 2, role: TitleRole::Ignored },
                        ],
                        ..Overrides::default()
                    };
                    let found = planned(&disc, Some(&overrides));
                    let wanted: Vec<u32> = found.wanted_titles().map(|title| title.title).collect();
                    assert_eq!(wanted, [1], "{row:?}");
                }
                TitleRow::AfterTheLimit => {
                    let disc = made(
                        false,
                        &[("1:40:00", "1", "", ENG), ("1:40:00", "2", "", ENG), ("1:40:00", "3", "", ENG)],
                    );
                    let found = planned(&disc, None);
                    assert_eq!(found.titles.len(), 3, "{row:?}");
                    let fallen = fallen_back(&found, 2).expect("the plan has titles");
                    let kept: Vec<u32> = fallen.titles.iter().map(|title| title.title).collect();
                    assert_eq!(kept, [1, 2], "{row:?}");
                }
                TitleRow::Picture3d => {
                    let flat: &[(u32, &str)] = &[(1, "Video"), (6, "Mpeg4")];
                    let depth: &[(u32, &str)] = &[(1, "Video"), (6, "Mpeg4-MVC")];
                    let streams: &[(u32, &[(u32, &str)])] = &[(0, flat), (1, depth)];
                    let disc = disc_of(&scan_text(&[(1, "Blu-ray disc")], &[(0, &[(9, "1:40:00")], streams)]));
                    let audio = AudioDecision {
                        kept: Vec::new(),
                        dropped: Vec::new(),
                        reference: None,
                        verdict_reference: None,
                        notes: Vec::new(),
                        reviews: Vec::new(),
                        confidence: 0.95,
                        description_alignment: None,
                        menu: Vec::new(),
                        in_doubt: Vec::new(),
                        remembered_by: Vec::new(),
                        doubted_by_menu: false,
                    };
                    let subtitles = SubtitleDecision {
                        kept: Vec::new(),
                        dropped: Vec::new(),
                        set_aside: Vec::new(),
                        full: Vec::new(),
                        groups: Vec::new(),
                        dialogue_group: None,
                        dialogue_pick: None,
                        pairs: Vec::new(),
                        case: SubtitleCase::NoEnglish,
                        confidence: 1.0,
                        notes: Vec::new(),
                        reviews: Vec::new(),
                        in_doubt: Vec::new(),
                        remembered_by: Vec::new(),
                        called_commentary: Vec::new(),
                    };
                    let answers = Answers::before_choices(&Settings::default());
                    let title = disc.title(0).expect("the title");
                    let file = layout(title, &wanted_languages(None), &audio, &subtitles, &answers);
                    let video: Vec<u32> = file
                        .tracks
                        .iter()
                        .filter(|track| track.kind == StreamKind::Video)
                        .map(|track| track.stream)
                        .collect();
                    assert_eq!(video, [0], "{row:?}");
                }
            }
        }
    }

    /// Where the choice is that about extras, a title of the row's disc is one once they are kept.
    #[test]
    fn every_title_row_of_extras_is_kept_when_extras_are() {
        let answers = Answers { extras: KeepOrLeave::Keep, before_choices: false, ..today() };
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let (film, show) = (TmdbKind::Movie, TmdbKind::Tv);
        for row in TitleRow::ALL {
            if row.choice() != Governs::Choice(&[Key::Extras]) {
                continue;
            }
            // Title 2 is the one that is left out today.
            let (kind, types, disc): (TmdbKind, &[&str], Disc) = match row {
                TitleRow::NotTheMainMovie => (
                    film,
                    &["MainMovie", "Extra"],
                    made(false, &[("1:40:00", "1", "", ENG), ("1:20:00", "2", "", ENG)]),
                ),
                TitleRow::WithoutLabel => {
                    (film, &[], made(true, &[("1:40:00", "1", "FPL_MainFeature", ENG), ("1:20:00", "2", "", ENG)]))
                }
                TitleRow::TooShortForAFilm => {
                    (film, &[], made(false, &[("1:40:00", "1", "", ENG), ("0:30:00", "2", "", ENG)]))
                }
                TitleRow::ShorterTitle => {
                    (film, &[], made(false, &[("1:40:00", "1,2,3,4", "", ENG), ("1:20:00", "9", "", ENG)]))
                }
                // The title is suggested as an extra, and the sheet asks (KP6-R12).
                TitleRow::UnlikeTheEpisodes => continue,
                TitleRow::NotAnEpisode => {
                    (show, &["Episode", "Extra"], made(false, &[("0:43:00", "1", "", ENG), ("0:30:00", "2", "", ENG)]))
                }
                TitleRow::NotOfEpisodeLength => {
                    (show, &[], made(false, &[("0:40:00", "1", "", ENG), ("0:10:00", "2", "", ENG)]))
                }
                other => panic!("{other:?} has no disc here"),
            };
            let known = (!types.is_empty()).then(|| record(&disc, types).0);
            let overrides = Overrides { identity: Some(TmdbIdentity { kind, id: 1 }), ..Overrides::default() };
            let inputs = PlanInputs {
                disc: &disc,
                fingerprint: None,
                disc_id: None,
                lookups: LookupInputs { discdb_by_fingerprint: known.as_ref(), ..LookupInputs::default() },
                remembered: None,
                overrides: Some(&overrides),
                earlier: None,
                sessions: &[],
                library: &library,
                settings: &settings,
            };
            let roles = |answers: &Answers| -> Vec<(u32, bool)> {
                let plan = plan_with(&inputs, answers).expect("the disc has titles");
                let is_extra = |role: &PlannedRole| matches!(role, PlannedRole::Extra { .. });
                plan.titles.iter().map(|title| (title.title, is_extra(&title.role))).collect()
            };
            assert_eq!(roles(&answers), [(1, false), (2, true)], "{row:?}");
            assert_eq!(roles(&today()), [(1, false)], "{row:?}");
        }
    }

    #[test]
    fn every_title_row_names_its_choice_or_says_why_not() {
        // None stands for a fact about the disc.
        let expected: [(TitleRow, Option<&[Key]>); 22] = [
            (TitleRow::TooShortToList, None),
            (TitleRow::ListedBefore, None),
            (TitleRow::EmptyTrack, None),
            (TitleRow::MenuLoop, None),
            (TitleRow::NoLength, None),
            (TitleRow::NotTheMainMovie, Some(&[Key::Extras])),
            (TitleRow::WithoutLabel, Some(&[Key::Extras])),
            (TitleRow::NarrativeVariant, Some(&[Key::SoundForBlind])),
            (TitleRow::OtherLanguageVariant, Some(&[Key::SoundLanguages])),
            (TitleRow::PlaysOthers, None),
            (TitleRow::TooShortForAFilm, Some(&[Key::Extras])),
            (TitleRow::ShorterVersion, Some(&[Key::Cuts])),
            (TitleRow::ShorterTitle, Some(&[Key::Extras])),
            (TitleRow::PartOfTheFilm, None),
            (TitleRow::SamePicture, None),
            (TitleRow::AnotherCut, Some(&[Key::Cuts])),
            (TitleRow::UnlikeTheEpisodes, Some(&[Key::Extras])),
            (TitleRow::NotAnEpisode, Some(&[Key::Extras])),
            (TitleRow::NotOfEpisodeLength, Some(&[Key::Extras])),
            (TitleRow::TheUsersWord, None),
            (TitleRow::AfterTheLimit, None),
            (TitleRow::Picture3d, Some(&[Key::Picture3d])),
        ];
        assert_eq!(TitleRow::ALL, expected.map(|(row, _)| row));
        for (row, keys) in expected {
            match (row.choice(), keys) {
                (Governs::Choice(found), Some(keys)) => assert_eq!(found, keys, "{row:?}"),
                (Governs::Fact(why), None) => assert!(!why.is_empty(), "{row:?}"),
                (found, _) => panic!("{row:?} gives {found:?}"),
            }
        }
    }
}
