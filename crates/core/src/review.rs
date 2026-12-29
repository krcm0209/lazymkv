//! The closed sets of review reasons and notes: design spec 8.8's table of review reasons with 8.6 "Content"'s
//! `commentary_detected`, and the notes of 8.6 step 6,
//! 8.7 "Text" and "Other tracks", 8.9, 7, 6.3 step 6a, 10.2 (ToolMissing), D9, RP7 and design part 10.8. Every rule
//! of phase 1 returns these enums, never strings: a result's `reviews` field holds `ReviewReason`s sorted by the table's order and
//! unique (`sorted_unique`), its `notes` field holds `Noted` entries in the order the rule raised them. The serde and
//! `as_str` spellings are the spec's snake_case strings; four notes the spec describes only in words take this plan's
//! spelling (`possible_audio_description`, `lossy_before_lossless`, `direct_mode_fallback`, `label_rule_unavailable`),
//! which the owner confirmed (ruling OR8, 2026-10-17); the rulings plan adds a thirteenth, `unlisted_label_cut` (OR16),
//! and phase 2 a fourteenth, `subtitle_text_unread` (design part 10.8, P19). The review reason
//! `remembered_streams_differ` is spec 5's (the owner's ruling of 2026-12-01, the remembered-stream-list design), and
//! `film_too_short` is PU-1's, `episode_misnumbered` and `episode_length_off` PU-2's (spec 16.1), and `folder_found`
//! is the library folders plan's (LF-R6).
//! Written from the spec (RP20); used by Tasks 4 to 18.

/// A reason that holds a job for review: spec 8.8's table in its order, with 8.6 "Content"'s commentary_detected placed
/// after audio_reference_unclear, the library folders plan's folder_found after identity_ambiguous, PU-1's
/// film_too_short after title_ambiguous and PU-2's episode_misnumbered and episode_length_off after episode_unlisted
/// (the derived order, which `sorted_unique` sorts by). The serde and `as_str` spelling is the spec's snake_case
/// string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewReason {
    /// Spec 8.1 step 6: nothing identified the work (identity confidence 0).
    IdentityUnknown,
    /// Spec 8.1 step 5: several plausible TMDb results that row 4 does not cover, or a failed or impossible runtime
    /// check (0.50; rows 4 and 5 as amended by the owner's ruling A2 of 2026-11-23, pull request 7's notes), or a
    /// TMDb-only identification with `tmdb_only_autofile` off (capped at 0.84).
    IdentityAmbiguous,
    /// The library folders plan (LF-R6): the library has a folder that looks like this film or show, or the folder
    /// picked for it is gone, and the user has not said which folder it goes in.
    FolderFound,
    /// Spec 8.3 rules 3.4, 3.5, 3.6 and 4: the feature cannot be told from its rivals, rule 3's lone feature is itself a
    /// play-all of other titles (3.5's hold, ruling G1), or its runtime is far from TMDb's.
    TitleAmbiguous,
    /// Spec 16.1 (PU-1): every title filed as the film runs under 75% of TMDb's running time.
    FilmTooShort,
    /// Spec 8.3 rule 3.7: the rival titles are largely different content.
    MultipleFeatures,
    /// Spec 8.3 and 8.4: a cut without an edition name.
    UnnamedCut,
    /// Spec 8.5: a TV disc no database maps to episodes.
    TvUnmapped,
    /// Phase 4 design part 6 (Z4-6) and ruling T42-R1: a TheDiscDB-mapped episode whose number TMDb's season answer
    /// does not list, or whose season the show's record does not list.
    EpisodeUnlisted,
    /// Spec 16.1 (PU-2): a TheDiscDB-mapped episode whose name TMDb gives to other episodes of its season.
    EpisodeMisnumbered,
    /// Spec 16.1 (PU-2): a TheDiscDB-mapped episode title whose running time is far from what TMDb gives its number.
    EpisodeLengthOff,
    /// Spec 8.6 step 6: the original language is wanted but no stream carries it.
    OriginalLanguageMissing,
    /// Spec 8.6 step 6: no stream in a wanted language and none without a language.
    NoWantedAudio,
    /// Spec 8.6 "Content" and D21: the content rule's veto (the programme reference is not the first track of its
    /// language, and that first track is lossless or has more than two channels).
    AudioReferenceUnclear,
    /// Spec 8.6 "Content", RP7 and section 17 row 13's fallback: the content rule found the commentary pattern.
    CommentaryDetected,
    /// Spec 8.7: an alignment in the in-between band, no dialogue group, more than two dialogue tracks, or text that
    /// disagrees with the counts and timing.
    SubtitleAmbiguous,
    /// Spec 5 (the owner's ruling of 2026-12-01, the remembered-stream-list design): the scan lists other audio or
    /// subtitle streams for this title than its remembered answers were given for, so those answers were not applied.
    RememberedStreamsDiffer,
    /// Spec 7 and 8.9: the final path is taken by a file this job did not create.
    PathCollision,
    /// Spec 6.3 step 6: the whole-disc copy completed with hash failures (MSG:5079).
    CopyHashErrors,
    /// Spec 6.2 step 7: a title failed verification a second time.
    VerifyFailed,
    /// Spec 6.2 step 7: a saved title logged read errors (MSG:2003).
    ReadErrors,
}

impl ReviewReason {
    /// Every review reason: spec 8.8's table in its order, with commentary_detected (8.6 "Content") after
    /// audio_reference_unclear, folder_found (LF-R6) after identity_ambiguous, film_too_short (PU-1) after
    /// title_ambiguous and episode_misnumbered and episode_length_off (PU-2) after episode_unlisted. Spec 8.8.
    pub const ALL: [ReviewReason; 21] = [
        ReviewReason::IdentityUnknown,
        ReviewReason::IdentityAmbiguous,
        ReviewReason::FolderFound,
        ReviewReason::TitleAmbiguous,
        ReviewReason::FilmTooShort,
        ReviewReason::MultipleFeatures,
        ReviewReason::UnnamedCut,
        ReviewReason::TvUnmapped,
        ReviewReason::EpisodeUnlisted,
        ReviewReason::EpisodeMisnumbered,
        ReviewReason::EpisodeLengthOff,
        ReviewReason::OriginalLanguageMissing,
        ReviewReason::NoWantedAudio,
        ReviewReason::AudioReferenceUnclear,
        ReviewReason::CommentaryDetected,
        ReviewReason::SubtitleAmbiguous,
        ReviewReason::RememberedStreamsDiffer,
        ReviewReason::PathCollision,
        ReviewReason::CopyHashErrors,
        ReviewReason::VerifyFailed,
        ReviewReason::ReadErrors,
    ];

    /// The spec's snake_case spelling, the same string serde writes. Spec 8.8.
    pub fn as_str(self) -> &'static str {
        match self {
            ReviewReason::IdentityUnknown => "identity_unknown",
            ReviewReason::IdentityAmbiguous => "identity_ambiguous",
            ReviewReason::FolderFound => "folder_found",
            ReviewReason::TitleAmbiguous => "title_ambiguous",
            ReviewReason::FilmTooShort => "film_too_short",
            ReviewReason::MultipleFeatures => "multiple_features",
            ReviewReason::UnnamedCut => "unnamed_cut",
            ReviewReason::TvUnmapped => "tv_unmapped",
            ReviewReason::EpisodeUnlisted => "episode_unlisted",
            ReviewReason::EpisodeMisnumbered => "episode_misnumbered",
            ReviewReason::EpisodeLengthOff => "episode_length_off",
            ReviewReason::OriginalLanguageMissing => "original_language_missing",
            ReviewReason::NoWantedAudio => "no_wanted_audio",
            ReviewReason::AudioReferenceUnclear => "audio_reference_unclear",
            ReviewReason::CommentaryDetected => "commentary_detected",
            ReviewReason::SubtitleAmbiguous => "subtitle_ambiguous",
            ReviewReason::RememberedStreamsDiffer => "remembered_streams_differ",
            ReviewReason::PathCollision => "path_collision",
            ReviewReason::CopyHashErrors => "copy_hash_errors",
            ReviewReason::VerifyFailed => "verify_failed",
            ReviewReason::ReadErrors => "read_errors",
        }
    }
}

impl std::str::FromStr for ReviewReason {
    type Err = String;

    /// Only the exact spellings of `as_str` are accepted.
    fn from_str(text: &str) -> Result<ReviewReason, String> {
        ReviewReason::ALL
            .into_iter()
            .find(|reason| reason.as_str() == text)
            .ok_or_else(|| format!("\"{text}\" is not a review reason (spec 8.8)"))
    }
}

/// A note on a job: recorded with the decision, never holding the job (spec 8.6 step 6, 8.7, 8.9, 7, 6.3 step 6a,
/// 10.2, D9, RP7, and 8.3 rule 1 under OR5). The serde and `as_str` spelling is the spec's snake_case string, or this
/// plan's for the four the spec describes in words and for `unlisted_label_cut` (OR16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    /// Spec 8.6 step 6: a kept track that is lossy, has two channels or fewer and is not the first of its language;
    /// names the track.
    PossibleCommentary,
    /// RP7: the content rule's ad-pattern and note-ad verdicts (a possible audio description).
    PossibleAudioDescription,
    /// Spec 8.6 step 6: the first track is lossy while a lossless track of the same language with fewer channels exists.
    LosslessOriginalAvailable,
    /// Spec 8.6 step 6: no English stream, but the original language is present.
    NoEnglishAudio,
    /// D9's first default: a lossy track with more channels was placed before a lossless one; names the lossy track.
    LossyBeforeLossless,
    /// Spec 8.7 "Other tracks": a track that is not full and has 150 events or more was dropped; names the track.
    PartialSubtitleDropped,
    /// Spec 8.7 "Text": the text's verdict differs from the counts and timing; names the track.
    SubtitleTextDisagrees,
    /// Design part 10.8 (P19) and spec 8.7 "Text": step 10 did not read a stream (its run passed the time cap; the
    /// reader, the decoder or ocrs refused or failed on it; or its events disagreed with ffprobe's). Names the stream;
    /// the detail is `tracks::subtitle::unread_detail`'s, with no subtitle text. It raises no review and never holds
    /// the job. Not the text rule's `subtitle_text_unreadable` class. Def: T5-2. Use: T5-2, T5-6, T5-15.
    SubtitleTextUnread,
    /// Spec 8.9: the Jellyfin 10 compatibility tag was left out (a year-like TMDb ID without an IMDb or TVDB ID).
    CompatTagOmitted,
    /// Spec 7 "Overwriting": a recorded file that no longer matches its record was left alone.
    OldFileKept,
    /// Spec 7 "Tuning evidence": tuning_root was unreachable or short of space; the evidence is written later.
    TuningEvidencePending,
    /// Spec 6.3 step 6a and its second read failure: the job switched to Direct mode ("a note records the switch").
    DirectModeFallback,
    /// Spec 8.3 rule 2 and 10.2 ToolMissing: MakeMKV did not report Java, so the label rule does not apply ("a note
    /// records why").
    LabelRuleUnavailable,
    /// Spec 8.3 rule 1 under ruling OR5 (2026-10-17): a Java label names a cut TheDiscDB does not list as a main movie.
    /// The detail states only that fact, naming the title and its label as the scan wrote it ("title 54's label
    /// FPL_MainFeature_R names a cut TheDiscDB does not list as a main movie", ruling H3).
    UnlistedLabelCut,
    /// Engine menu maps design part 12 (EO-2): `tracks::audio::decide_audio` dropped a stream on the disc's menu's
    /// word. Names the stream; the detail is one sentence with the menu's role and the shown labels of the choices
    /// that carry it, in map order. It raises no review.
    MenuDropped,
    /// Engine menu maps design parts 12 and 13.3 (EO-5): the menu disagrees with the programme reference, so nothing
    /// was dropped on the menu's word. Names the reference when the menu confirms it as a commentary or an audio
    /// description; names no stream when dropping the confirmed tracks would change the reference. It goes with the
    /// review reason audio_reference_unclear.
    MenuReferenceConflict,
    /// Agent mode (KF-13): agent mode is on and the disc's menu files were not kept, because they are over the cap or
    /// could not be copied. The detail is the sentence that says which. It names no stream and the job goes on as it
    /// does today.
    MenuFilesNotKept,
    /// Agent mode's engine step (SC-8): agent mode is on and the disc's menu map was not used, so the decision was made
    /// without it. The detail is the sentence that says why. It names no stream and the job goes on as it does today.
    MenuMapNotUsed,
    /// The what-to-keep design, part 10 (KP4-R9): agent mode is on and no menu map was made, because nothing in the
    /// disc's menu can change what is kept. The detail is the sentence that says so. It names no stream and holds no
    /// job.
    MenuMapNotNeeded,
    /// The what-to-keep design, parts 9.4 and 9.6 (KP2-R6): a version of the film, a variant of a cut or a long title
    /// that is left out. The detail is the sentence that names it and says why. It names no stream and never holds a
    /// job.
    TitleLeftOut,
    /// The what-to-keep design, part 10 (KP4-R7): a measuring pass was due for the title and has no result, so what it
    /// would have told is not known. The detail is the sentence that says what. It names no stream, and it goes with a
    /// review reason.
    PassMissing,
    /// The what-to-keep design, part 9.5 (KP6-R1): with the extras kept, the titles that are none because they have no
    /// sound or repeat one clip. The detail is the sentence that names them all. It names no stream and never holds a
    /// job.
    ExtraLeftOut,
}

impl Note {
    /// Every note, in the order of the enum. Spec 8.6, 8.7, 8.9, 7, 8.3 rule 1 (OR5, OR16), design part 10.8, engine
    /// menu maps design part 12, the what-to-keep design parts 9.4, 9.5 and 10.
    pub const ALL: [Note; 22] = [
        Note::PossibleCommentary,
        Note::PossibleAudioDescription,
        Note::LosslessOriginalAvailable,
        Note::NoEnglishAudio,
        Note::LossyBeforeLossless,
        Note::PartialSubtitleDropped,
        Note::SubtitleTextDisagrees,
        Note::SubtitleTextUnread,
        Note::CompatTagOmitted,
        Note::OldFileKept,
        Note::TuningEvidencePending,
        Note::DirectModeFallback,
        Note::LabelRuleUnavailable,
        Note::UnlistedLabelCut,
        Note::MenuDropped,
        Note::MenuReferenceConflict,
        Note::MenuFilesNotKept,
        Note::MenuMapNotUsed,
        Note::MenuMapNotNeeded,
        Note::TitleLeftOut,
        Note::PassMissing,
        Note::ExtraLeftOut,
    ];

    /// The snake_case spelling, the same string serde writes. Spec 8.6, 8.7, 8.9, 7.
    pub fn as_str(self) -> &'static str {
        match self {
            Note::PossibleCommentary => "possible_commentary",
            Note::PossibleAudioDescription => "possible_audio_description",
            Note::LosslessOriginalAvailable => "lossless_original_available",
            Note::NoEnglishAudio => "no_english_audio",
            Note::LossyBeforeLossless => "lossy_before_lossless",
            Note::PartialSubtitleDropped => "partial_subtitle_dropped",
            Note::SubtitleTextDisagrees => "subtitle_text_disagrees",
            Note::SubtitleTextUnread => "subtitle_text_unread",
            Note::CompatTagOmitted => "compat_tag_omitted",
            Note::OldFileKept => "old_file_kept",
            Note::TuningEvidencePending => "tuning_evidence_pending",
            Note::DirectModeFallback => "direct_mode_fallback",
            Note::LabelRuleUnavailable => "label_rule_unavailable",
            Note::UnlistedLabelCut => "unlisted_label_cut",
            Note::MenuDropped => "menu_dropped",
            Note::MenuReferenceConflict => "menu_reference_conflict",
            Note::MenuFilesNotKept => "menu_files_not_kept",
            Note::MenuMapNotUsed => "menu_map_not_used",
            Note::MenuMapNotNeeded => "menu_map_not_needed",
            Note::TitleLeftOut => "title_left_out",
            Note::PassMissing => "pass_missing",
            Note::ExtraLeftOut => "extra_left_out",
        }
    }
}

impl std::str::FromStr for Note {
    type Err = String;

    /// Only the exact spellings of `as_str` are accepted.
    fn from_str(text: &str) -> Result<Note, String> {
        Note::ALL
            .into_iter()
            .find(|note| note.as_str() == text)
            .ok_or_else(|| format!("\"{text}\" is not a note (spec 8.6, 8.7, 8.9, 7)"))
    }
}

/// A note as a rule raised it: which note, the scan stream it names (PossibleCommentary, PartialSubtitleDropped,
/// LossyBeforeLossless, SubtitleTextDisagrees, SubtitleTextUnread; None for a note on the title or the job) and one
/// plain sentence of detail. Spec 8.6 step 6, 8.7, 8.9, 7, design part 10.8.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Noted {
    /// Which note.
    pub note: Note,
    /// The scan's stream number the note names, or None.
    pub stream: Option<u32>,
    /// One plain sentence of detail.
    pub detail: String,
}

/// `reasons` sorted by the enum's order (spec 8.8's table, with commentary_detected after audio_reference_unclear) and
/// without repeats: the form of every `reviews` field.
pub fn sorted_unique(reasons: Vec<ReviewReason>) -> Vec<ReviewReason> {
    let mut reasons = reasons;
    reasons.sort();
    reasons.dedup();
    reasons
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    /// One review reason: its spec spelling through as_str, serde both ways and FromStr, and its place in ALL.
    fn reason_round_trips(reason: ReviewReason, text: &str) {
        assert_eq!(reason.as_str(), text);
        assert_eq!(serde_json::to_value(reason).unwrap(), Value::String(text.to_string()));
        assert_eq!(serde_json::from_value::<ReviewReason>(Value::String(text.to_string())).unwrap(), reason);
        assert_eq!(text.parse::<ReviewReason>(), Ok(reason));
        assert!(ReviewReason::ALL.contains(&reason), "{text} is missing from ALL");
    }

    /// One note, checked the same four ways.
    fn note_round_trips(note: Note, text: &str) {
        assert_eq!(note.as_str(), text);
        assert_eq!(serde_json::to_value(note).unwrap(), Value::String(text.to_string()));
        assert_eq!(serde_json::from_value::<Note>(Value::String(text.to_string())).unwrap(), note);
        assert_eq!(text.parse::<Note>(), Ok(note));
        assert!(Note::ALL.contains(&note), "{text} is missing from ALL");
    }

    /// One #[test] function per row: `name: value => "spelling",`, each calling `$check(value, "spelling")`.
    macro_rules! round_trips {
        ($check:ident { $($name:ident: $value:expr => $text:literal,)* }) => {
            $(
                #[test]
                fn $name() {
                    $check($value, $text);
                }
            )*
        };
    }

    round_trips!(reason_round_trips {
        review_reason_identity_unknown_round_trips: ReviewReason::IdentityUnknown => "identity_unknown",
        review_reason_identity_ambiguous_round_trips: ReviewReason::IdentityAmbiguous => "identity_ambiguous",
        review_reason_folder_found_round_trips: ReviewReason::FolderFound => "folder_found",
        review_reason_title_ambiguous_round_trips: ReviewReason::TitleAmbiguous => "title_ambiguous",
        review_reason_film_too_short_round_trips: ReviewReason::FilmTooShort => "film_too_short",
        review_reason_multiple_features_round_trips: ReviewReason::MultipleFeatures => "multiple_features",
        review_reason_unnamed_cut_round_trips: ReviewReason::UnnamedCut => "unnamed_cut",
        review_reason_tv_unmapped_round_trips: ReviewReason::TvUnmapped => "tv_unmapped",
        review_reason_episode_unlisted_round_trips: ReviewReason::EpisodeUnlisted => "episode_unlisted",
        review_reason_episode_misnumbered_round_trips: ReviewReason::EpisodeMisnumbered => "episode_misnumbered",
        review_reason_episode_length_off_round_trips: ReviewReason::EpisodeLengthOff => "episode_length_off",
        review_reason_original_language_missing_round_trips: ReviewReason::OriginalLanguageMissing => "original_language_missing",
        review_reason_no_wanted_audio_round_trips: ReviewReason::NoWantedAudio => "no_wanted_audio",
        review_reason_audio_reference_unclear_round_trips: ReviewReason::AudioReferenceUnclear => "audio_reference_unclear",
        review_reason_commentary_detected_round_trips: ReviewReason::CommentaryDetected => "commentary_detected",
        review_reason_subtitle_ambiguous_round_trips: ReviewReason::SubtitleAmbiguous => "subtitle_ambiguous",
        review_reason_remembered_streams_differ_round_trips: ReviewReason::RememberedStreamsDiffer => "remembered_streams_differ",
        review_reason_path_collision_round_trips: ReviewReason::PathCollision => "path_collision",
        review_reason_copy_hash_errors_round_trips: ReviewReason::CopyHashErrors => "copy_hash_errors",
        review_reason_verify_failed_round_trips: ReviewReason::VerifyFailed => "verify_failed",
        review_reason_read_errors_round_trips: ReviewReason::ReadErrors => "read_errors",
    });

    round_trips!(note_round_trips {
        note_possible_commentary_round_trips: Note::PossibleCommentary => "possible_commentary",
        note_possible_audio_description_round_trips: Note::PossibleAudioDescription => "possible_audio_description",
        note_lossless_original_available_round_trips: Note::LosslessOriginalAvailable => "lossless_original_available",
        note_no_english_audio_round_trips: Note::NoEnglishAudio => "no_english_audio",
        note_lossy_before_lossless_round_trips: Note::LossyBeforeLossless => "lossy_before_lossless",
        note_partial_subtitle_dropped_round_trips: Note::PartialSubtitleDropped => "partial_subtitle_dropped",
        note_subtitle_text_disagrees_round_trips: Note::SubtitleTextDisagrees => "subtitle_text_disagrees",
        note_subtitle_text_unread_round_trips: Note::SubtitleTextUnread => "subtitle_text_unread",
        note_compat_tag_omitted_round_trips: Note::CompatTagOmitted => "compat_tag_omitted",
        note_old_file_kept_round_trips: Note::OldFileKept => "old_file_kept",
        note_tuning_evidence_pending_round_trips: Note::TuningEvidencePending => "tuning_evidence_pending",
        note_direct_mode_fallback_round_trips: Note::DirectModeFallback => "direct_mode_fallback",
        note_label_rule_unavailable_round_trips: Note::LabelRuleUnavailable => "label_rule_unavailable",
        note_unlisted_label_cut_round_trips: Note::UnlistedLabelCut => "unlisted_label_cut",
        note_menu_dropped_round_trips: Note::MenuDropped => "menu_dropped",
        note_menu_reference_conflict_round_trips: Note::MenuReferenceConflict => "menu_reference_conflict",
        note_menu_files_not_kept_round_trips: Note::MenuFilesNotKept => "menu_files_not_kept",
        note_menu_map_not_used_round_trips: Note::MenuMapNotUsed => "menu_map_not_used",
        note_menu_map_not_needed_round_trips: Note::MenuMapNotNeeded => "menu_map_not_needed",
        note_title_left_out_round_trips: Note::TitleLeftOut => "title_left_out",
        note_pass_missing_round_trips: Note::PassMissing => "pass_missing",
        note_extra_left_out_round_trips: Note::ExtraLeftOut => "extra_left_out",
    });

    #[test]
    fn all_review_reasons_are_8_8s_table_with_8_6s_commentary_detected_in_order() {
        let spellings: Vec<&str> = ReviewReason::ALL.iter().map(|reason| reason.as_str()).collect();
        assert_eq!(
            spellings,
            [
                "identity_unknown",
                "identity_ambiguous",
                "folder_found",
                "title_ambiguous",
                "film_too_short",
                "multiple_features",
                "unnamed_cut",
                "tv_unmapped",
                "episode_unlisted",
                "episode_misnumbered",
                "episode_length_off",
                "original_language_missing",
                "no_wanted_audio",
                "audio_reference_unclear",
                "commentary_detected",
                "subtitle_ambiguous",
                "remembered_streams_differ",
                "path_collision",
                "copy_hash_errors",
                "verify_failed",
                "read_errors",
            ]
        );
        assert!(ReviewReason::ALL.windows(2).all(|pair| pair[0] < pair[1]), "ALL is in the enum's order");
    }

    #[test]
    fn episode_unlisted_reads_and_writes_as_its_word_and_sorts_after_tv_unmapped() {
        reason_round_trips(ReviewReason::EpisodeUnlisted, "episode_unlisted");
        let at = ReviewReason::ALL.iter().position(|reason| *reason == ReviewReason::EpisodeUnlisted).unwrap();
        assert_eq!(ReviewReason::ALL[at - 1], ReviewReason::TvUnmapped);
        assert_eq!(ReviewReason::ALL.len(), 21);
        let mixed = vec![
            ReviewReason::OriginalLanguageMissing,
            ReviewReason::EpisodeUnlisted,
            ReviewReason::TvUnmapped,
        ];
        assert_eq!(
            sorted_unique(mixed),
            vec![ReviewReason::TvUnmapped, ReviewReason::EpisodeUnlisted, ReviewReason::OriginalLanguageMissing]
        );
    }

    #[test]
    fn a_string_outside_the_review_reasons_is_refused() {
        assert_eq!(
            "Identity_Unknown".parse::<ReviewReason>(),
            Err("\"Identity_Unknown\" is not a review reason (spec 8.8)".to_string())
        );
        assert_eq!("".parse::<ReviewReason>(), Err("\"\" is not a review reason (spec 8.8)".to_string()));
        assert!(serde_json::from_value::<ReviewReason>(json!("possible_commentary")).is_err());
        assert!(serde_json::from_value::<ReviewReason>(json!("identity unknown")).is_err());
    }

    #[test]
    fn note_all_holds_twenty_one_notes_with_subtitle_text_unread_after_subtitle_text_disagrees() {
        let spellings: Vec<&str> = Note::ALL.iter().map(|note| note.as_str()).collect();
        assert_eq!(
            spellings,
            [
                "possible_commentary",
                "possible_audio_description",
                "lossless_original_available",
                "no_english_audio",
                "lossy_before_lossless",
                "partial_subtitle_dropped",
                "subtitle_text_disagrees",
                "subtitle_text_unread",
                "compat_tag_omitted",
                "old_file_kept",
                "tuning_evidence_pending",
                "direct_mode_fallback",
                "label_rule_unavailable",
                "unlisted_label_cut",
                "menu_dropped",
                "menu_reference_conflict",
                "menu_files_not_kept",
                "menu_map_not_used",
                "menu_map_not_needed",
                "title_left_out",
                "pass_missing",
                "extra_left_out",
            ]
        );
        assert!(Note::ALL.windows(2).all(|pair| pair[0] < pair[1]), "ALL is in the enum's order");
        // The text rule's class string is not a note (R3-worker-30): no existing spelling changes.
        assert!("subtitle_text_unreadable".parse::<Note>().is_err());
    }

    #[test]
    fn a_string_outside_the_notes_is_refused() {
        assert_eq!(
            "commentary_detected".parse::<Note>(),
            Err("\"commentary_detected\" is not a note (spec 8.6, 8.7, 8.9, 7)".to_string())
        );
        assert_eq!("Possible_Commentary".parse::<Note>(), Err("\"Possible_Commentary\" is not a note (spec 8.6, 8.7, 8.9, 7)".to_string()));
        assert!(serde_json::from_value::<Note>(json!("read_errors")).is_err());
    }

    #[test]
    fn a_noted_note_writes_its_note_stream_and_detail_in_that_order() {
        let named = Noted {
            note: Note::PossibleCommentary,
            stream: Some(3),
            detail: "stream 3 is lossy with 2 channels and not the first eng track".to_string(),
        };
        assert_eq!(
            serde_json::to_string(&named).unwrap(),
            r#"{"note":"possible_commentary","stream":3,"detail":"stream 3 is lossy with 2 channels and not the first eng track"}"#
        );
        let unnamed = Noted {
            note: Note::NoEnglishAudio,
            stream: None,
            detail: "no English stream; the original language spa is present".to_string(),
        };
        let text = serde_json::to_string(&unnamed).unwrap();
        assert_eq!(text, r#"{"note":"no_english_audio","stream":null,"detail":"no English stream; the original language spa is present"}"#);
        assert_eq!(serde_json::from_str::<Noted>(&text).unwrap(), unnamed);
    }

    #[test]
    fn sorted_unique_sorts_by_the_table_order_and_drops_repeats() {
        assert_eq!(
            sorted_unique(vec![
                ReviewReason::ReadErrors,
                ReviewReason::IdentityUnknown,
                ReviewReason::SubtitleAmbiguous,
                ReviewReason::IdentityUnknown,
                ReviewReason::NoWantedAudio,
                ReviewReason::ReadErrors,
            ]),
            vec![
                ReviewReason::IdentityUnknown,
                ReviewReason::NoWantedAudio,
                ReviewReason::SubtitleAmbiguous,
                ReviewReason::ReadErrors,
            ]
        );
        assert_eq!(sorted_unique(Vec::new()), Vec::<ReviewReason>::new());
        assert_eq!(sorted_unique(vec![ReviewReason::PathCollision]), vec![ReviewReason::PathCollision]);
    }
}
