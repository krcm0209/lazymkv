//! The decision document of one title, spec 6.4 step 11: "Decide tracks (8.6, 8.7) and disposition (8.8). A pure
//! function of the scan, the probes, the database answers and settings." `decide` runs the audio rule (8.6) and the
//! subtitle rule (8.7) with the owner's Override tracks (spec 11), lays the tracks out (8.10), builds the final path
//! (8.9, with spec 7's `path_collision` and spec 11's Resolve collision), fixes the three confidences of 8.8 and the
//! disposition; `same_path_reviews` is the job-level step that holds every title of a job whose final path another
//! title of the same job also builds (spec 7, 8.9's `path_collision`); `remember` is spec 11's Remember: a reviewed
//! job's decisions as a remembered-decisions file (spec 5).
//! Verification lowers no confidence: a failed or read-error rip holds the job through its review reason (6.2 step
//! 7, Open point 30). Written from the spec (RP20); used by `lazymkv-dev decide` (Task 16), the job reducer's
//! `DecisionDone` event (Task 14, `Disposition`) and phase 2's engine.

use std::collections::{BTreeMap, BTreeSet};

use crate::disc::{Disc, Title};
use crate::folders::WorkFolder;
use crate::keep::{Answers, Keep, MissingPass, Pass};
use crate::lang::{wanted_languages, Wanted};
use crate::lookup::tmdb::{TmdbIdentity, TmdbKind, TmdbRecord, TmdbSeason};
use crate::lookup::REMEMBERED_CONFIDENCE;
use crate::naming::{edition_label, movie_path_in, resolution_label, tv_path_in, NamedPath};
use crate::plan::guards::{
    name_verdict, off_length, short_film, NameVerdict, OffLength, ShortFilm, EPISODE_LENGTH_BAND_PERCENT,
    FILM_SHARE_FLOOR_PERCENT,
};
use crate::plan::movie::{edition_names, Feature, LibraryFacts};
use crate::plan::tv::Episode;
use crate::plan::{assigned_feature, kept_episode, Plan, PlannedRole, PlannedTitle};
use crate::remembered::{
    apply_audio, apply_subtitles, match_title, signature, stream_list, track_answers, AudioOverride, AudioOverrideEntry,
    By, Collision, Overrides, Remembered, RememberedTitle, StreamSignature, SubtitleOverride, SubtitleOverrideEntry,
    TitleRole, TrackAnswers,
};
use crate::review::{sorted_unique, Note, Noted, ReviewReason};
use crate::settings::{answers_of, configured_root, same_path, Settings};
use crate::tracks::audio::{decide_audio, AudioDecision, AudioDrop, AudioFacts};
use crate::tracks::layout::{layout, Layout};
use crate::tracks::subtitle::{decide_subtitles, SubtitleDecision, SubtitleDrop, SubtitleFacts};
use crate::tracks::SoundKind;
use crate::verify::ReadError;

/// The three confidences of spec 8.8 for one title: identity and title as the plan fixed them at 6.1 step 5 (1.00
/// where the owner's Set identity or Assign titles covers them), and track, which "does not exist until the Decide
/// step": the lower of the audio and subtitle confidences (8.7). Spec 8.8. Def: T13. Use: T16.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Confidences {
    /// The plan's identity confidence (8.1), or 1.00 after the owner's Set identity.
    pub identity: f64,
    /// The plan's title confidence (8.3, 8.5), or 1.00 after the owner's Assign titles.
    pub title: f64,
    /// `track_confidence` of the audio and subtitle decisions.
    pub track: f64,
}

/// What 8.8 does with a decided job: file it automatically, or hold it for review with its rip or disc copy kept
/// (D1). Spec 8.8. Def: T13. Use: T14, T16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    /// No review reason and every confidence at or above `auto_threshold`.
    AutoFile,
    /// Any review reason, or any confidence below `auto_threshold` (the job enters NeedsReview, 6.4 step 12).
    NeedsReview,
}

impl Disposition {
    /// Both values, in 8.8's order.
    pub const ALL: [Disposition; 2] = [Disposition::AutoFile, Disposition::NeedsReview];

    /// The serde spelling: "auto_file" or "needs_review".
    pub fn as_str(self) -> &'static str {
        match self {
            Disposition::AutoFile => "auto_file",
            Disposition::NeedsReview => "needs_review",
        }
    }
}

impl std::str::FromStr for Disposition {
    type Err = String;

    /// Only the two spellings of `as_str`.
    fn from_str(text: &str) -> Result<Disposition, String> {
        Disposition::ALL
            .into_iter()
            .find(|value| value.as_str() == text)
            .ok_or_else(|| format!("'{text}' is not a disposition (auto_file, needs_review)"))
    }
}

/// AutoFile only with no review reason and every confidence >= settings.auto_threshold (8.8: "A job files
/// automatically only if it has no review reason and all three confidences are at or above `auto_threshold`").
/// Reads settings.auto_threshold only. Def: T13. Use: T13, T16.
pub fn disposition(confidences: &Confidences, reviews: &[ReviewReason], settings: &Settings) -> Disposition {
    let threshold = settings.auto_threshold;
    let confident = [confidences.identity, confidences.title, confidences.track].into_iter().all(|value| value >= threshold);
    if reviews.is_empty() && confident {
        Disposition::AutoFile
    } else {
        Disposition::NeedsReview
    }
}

/// The lower of the two (8.7 "The job's track confidence is the lower of the audio and subtitle values"); each
/// already carries 1.00 where remembered or review overrides cover every one of its streams (Tasks 8 and 10).
/// Spec 8.7, 8.8. Def: T13. Use: T13.
pub fn track_confidence(audio: &AudioDecision, subtitles: &SubtitleDecision) -> f64 {
    audio.confidence.min(subtitles.confidence)
}

/// Everything 6.4 step 11 decides from: the plan of 6.1 step 5 with the planned title being decided and its scan
/// title, the facts the file phase measured (6.4 steps 9 to 10a), the TMDb record for naming, the library facts (8.4,
/// 7), the rip's review reasons and read errors (6.2 step 7, 6.3), the owner's review decisions (spec 11) and the
/// settings. Spec 6.4 step 11. Def: T13. Use: T16.
pub struct DecisionInputs<'a> {
    /// The job's plan: its identity and title confidences, reviews, notes, wanted languages and titles. After a wait in
    /// AwaitingLookup it is the refreshed plan (`plan::refresh_identity` over the answered lookups, which the reducer asks
    /// for with `job::Action::RefreshIdentity`), so the late TheDiscDB and TMDb answers reach the decision (8.1).
    pub plan: &'a Plan,
    /// The scan the plan was made from: the owner's Assign titles leaves out a title it lacks, as Task 7's re-plan
    /// (`assigned_entries`) does (Open point 32).
    pub disc: &'a Disc,
    /// The title being decided; one of `plan.titles`.
    pub planned: &'a PlannedTitle,
    /// The scan title of `planned` (`planned.title == title.number`).
    pub title: &'a Title,
    /// 8.6's facts (MD5s, ffprobe profiles, TheDiscDB's title, content verdicts, remembered overrides); `decide` sets
    /// `reviewed` to `overrides.audio_of(title.number)` when overrides are given.
    pub audio: AudioFacts<'a>,
    /// 8.7's facts (events, removed streams, TheDiscDB's title, text decisions, remembered overrides); `decide` sets
    /// `reviewed` to `overrides.subtitles_of(title.number)` when overrides are given.
    pub subtitles: SubtitleFacts<'a>,
    /// The TMDb record for naming (None: no path can be built; the reviews already hold identity_unknown or _ambiguous).
    pub record: Option<&'a TmdbRecord>,
    /// 8.4's library facts and spec 7's path collision, read by phase 2 (RP18).
    pub library: &'a LibraryFacts,
    /// 6.2 step 7's outcome for this title's rip (verify_failed, read_errors) and 6.3's copy_hash_errors, carried in.
    pub rip_reviews: Vec<ReviewReason>,
    /// The rip's VerifyReport.read_errors (6.2 step 7 "with the error count and offsets").
    pub read_errors: Vec<ReadError>,
    /// The owner's review decisions (spec 11) at the disposition gate or on re-finalise.
    pub overrides: Option<&'a Overrides>,
    /// Spec 5 (the remembered-stream-list design): the remembered title matched to this scan title was remembered for
    /// another list of audio and subtitle streams (`remembered::TrackAnswers::Differ`). `decide` then applies none of
    /// the remembered track overrides, whatever `audio.remembered` and `subtitles.remembered` hold, and raises
    /// `remembered_streams_differ`, so the title is held whatever its confidences are.
    pub remembered_differs: bool,
    /// The measuring passes that were due for the title and have no result, as far as that leaves something to ask
    /// (`keep::asked_about`). Each raises a review reason and the note pass_missing (KP4-R7). Empty in the rules from
    /// before the choices. The what-to-keep design, part 10.
    pub missing: Vec<MissingPass>,
    /// What the look at the library gave (LF-R6, LF-R9): the folder the film or show is filed in, or the question that
    /// is still open. One for another identity than the record's says nothing. None when there was no look, or no
    /// folder that looks like the film or show: then the namer's own folder is used.
    pub folder: Option<&'a WorkFolder>,
    /// Spec 14; `decide` reads auto_threshold, movies_root and tv_root, and hands the rest to the rules it calls.
    pub settings: &'a Settings,
}

/// One title's file-phase decision (6.4 step 11). Not `Decision`, which is `subtitle::text::Decision`. Field order is
/// the document's key order. Def: T13. Use: T16.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FileDecision {
    /// The planned title's key (spec 5).
    pub title_key: String,
    /// 8.6's decision, the owner's Override tracks applied.
    pub audio: AudioDecision,
    /// 8.7's decision, the owner's Override tracks applied. Its tracks' `default` stays false: the file's default
    /// subtitle is `layout`'s (8.10, `tracks::layout::default_subtitle`; the shared interfaces' doc of the field).
    pub subtitles: SubtitleDecision,
    /// 8.10's tracks of the final file.
    pub layout: Layout,
    /// 8.9's resolution label of the first video stream's height; None without a video height.
    pub resolution: Option<String>,
    /// 8.4's edition name as filed (through `edition_label`); None for an episode or an unnamed cut.
    pub edition: Option<String>,
    /// 8.9's final path; None when it cannot be built (no record, identity, root or video height, a record of the
    /// other kind than the role's, or an episode without season or episode number).
    pub path: Option<NamedPath>,
    /// The keep-both copy label `path` was built with (`Some(n)` exactly when the keep-both rule gave it the label
    /// `n`, phase 3 design, part 6.7); None otherwise, and then no key is written (T33-R8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<u32>,
    /// What held the title for `episode_unlisted` (T42-R1): `Some` exactly when `reviews` holds it; None otherwise, and
    /// then no key is written, so a record written before the key existed reads and writes byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unlisted: Option<UnlistedEpisode>,
    /// What held the title for `episode_misnumbered` (PU-2): `Some` exactly when `reviews` holds it; None otherwise,
    /// and then no key is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub misnumbered: Option<MisnumberedEpisode>,
    /// What held the title for `episode_length_off` (PU-2): `Some` exactly when `reviews` holds it; None otherwise,
    /// and then no key is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_length: Option<OffLength>,
    /// What held the film for `film_too_short` (PU-1): `Some` exactly when `reviews` holds it; None otherwise, and then
    /// no key is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<ShortFilm>,
    /// The due passes without a result that the title is held for (KP4-R7), each with the tracks it asks about: what
    /// the sheet says then is not that lazymkv found a doubt (KP4-E18). Empty otherwise, and then no key is written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<MissingPass>,
    pub confidences: Confidences,
    /// Sorted and unique (`review::sorted_unique`).
    pub reviews: Vec<ReviewReason>,
    /// The plan's notes, then the audio decision's, the subtitle decision's, those of the missing passes and the naming
    /// notes, in that order.
    pub notes: Vec<Noted>,
    /// The rip's read errors, carried unchanged (6.2 step 7).
    pub read_errors: Vec<ReadError>,
    pub disposition: Disposition,
}

/// A mapped episode TMDb's season does not list (phase 4 design part 6, Z4-6; T42-R1), as the sheet's sentence 2
/// says it. Def: phase 4 pull request 2, Task 2.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UnlistedEpisode {
    /// The title's season as planned.
    pub season: u32,
    /// Every episode number of the title as planned, ascending (not only those TMDb does not list).
    pub episodes: Vec<u32>,
    /// How many episodes the season answer in hand lists; None when the show's record does not list the season.
    pub listed: Option<u32>,
}

/// A mapped episode whose name TMDb gives to other episodes of the season (PU-2).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MisnumberedEpisode {
    pub season: u32,
    /// The numbers TheDiscDB gives, ascending.
    pub episodes: Vec<u32>,
    /// TheDiscDB's name.
    pub name: String,
    /// The numbers TMDb gives that name, one for each name of the title.
    pub fitting: Vec<u32>,
}

/// Spec 11's Resolve collision "keep both": the first distinguishing label (`- 2160p 2`); phase 3 design, part 6.7
/// takes the next free one, `KEEP_BOTH_COPY + LibraryFacts.copy_labels_taken`. Def: T13, P3-T11b. Use: T13, P3-T11b
/// (`title_doc`'s probe).
pub const KEEP_BOTH_COPY: u32 = 2;

/// Phase 3 design, part 6.7: the highest copy number the engine's `title_doc` tries for "keep both"; with that path
/// taken too, the never-replacing rename holds the job. Def: P3-T11b. Use: P3-T11b.
pub const COPY_LABEL_MAX: u32 = 99;

/// 6.4 step 11 and 8.8: decide_audio (with the wanted languages of the identity the job is filed under: whenever that
/// identity's TMDb record is given, `wanted_languages` of the record's original language, so a record fetched after
/// planning (a lookup that was pending, or the owner's Set identity) gives its original language; the plan's without a
/// record; R4, 8.6 "Languages") and decide_subtitles (facts with `reviewed` set from
/// `overrides.audio_of(title.number)` and `overrides.subtitles_of(title.number)`), layout (all three with the same
/// languages and answers, those of the settings, `Settings::answers`), the path (movie_path for a
/// feature, tv_path for an episode, by the filed role: the owner's Assign titles when it names any title, which then wins
/// whole as in a re-plan (Err for a planned title it ignores or does not name), else the planned role; no path when the
/// record's kind does not match the role (a movie record for a feature, a show record for an episode); resolution from
/// title.video_height, the edition through edition_names and edition_label; a planned Episode with season None builds no
/// path (path None) and adds tv_unmapped; a mapped episode TMDb's season does not list adds episode_unlisted and
/// sets `unlisted`, its path and title confidence unchanged (T42-R1, `episode_unlisted`); a mapped episode whose name
/// TMDb gives to other episodes of the season adds episode_misnumbered and sets `misnumbered`, likewise (PU-2,
/// `episode_misnumbered`); such an episode that is not misnumbered and runs more than 50% longer or shorter than TMDb
/// gives its numbers adds episode_length_off and sets `off_length`, likewise (PU-2, `episode_length_off`); a film whose
/// every title, and every version of it that an answer leaves out (`Plan.versions_left_out`, KP3-E35), runs under 75%
/// of the movie record's running time adds film_too_short and sets `short`, likewise (PU-1, `film_short`);
/// a Resolve collision answer (`overrides.collision`) for the decision's own plain final path, KeepBoth (copy
/// Some(2 + library.copy_labels_taken) while the collision exists: the next free copy label, phase 3 design, part 6.7)
/// or Replace, leaves path_collision unraised, and an answer for any other path resolves
/// nothing (spec 7); Discard never reaches decide, the engine discards the job), the three confidences (identity and
/// title from the plan; identity 1.00 when overrides.identity is Some, title 1.00 when overrides.titles is not empty; track
/// = min(audio, subtitle) after the remembered and review overrides set the parts they cover to 1.00), reviews = plan's
/// (less the reasons the owner's review answers: identity_unknown and identity_ambiguous when overrides.identity is Some;
/// title_ambiguous, multiple_features, unnamed_cut and tv_unmapped when overrides.titles is not empty) + audio's +
/// subtitles' + rip_reviews + remembered_streams_differ when `remembered_differs` (spec 5: the facts' remembered
/// overrides are then set aside before the two rules run, and only the owner's apply) + path_collision when
/// library.path_collision (and no KeepBoth or Replace answer names the
/// decision's plain final path, or no path is built) + folder_found when a path is built and the question which folder
/// of the library it goes in is open (LF-R6; `folder` of the record's own identity, whose folder in use the path is in,
/// LF-R9) + read_errors exactly when `read_errors` is not empty + what each of `missing` raises (`missing_pass`), notes
/// likewise, read_errors carried unchanged, disposition; NeedsReview whenever path is None. Verification lowers no
/// confidence: a failed or read-error rip holds the job through its review reason, which has the same effect on the
/// disposition as a confidence below auto_threshold (8.8). The owner's Assign titles, when it names any title, gives
/// the role the title is filed under exactly as Task 7's re-plan applies it (Open point 32), and that role chooses
/// movie_path or tv_path; a decision without a path is NeedsReview (a job with no final path cannot be filed; Open point
/// 38). Err for a planned title that is not in the plan or not the scan title given, a title the owner ignored or left
/// out of an Assign titles, a discarded job, a record of another identity than the job's, or settings with an open
/// question on what to keep (`Settings::answers`). Def: T13. Use: T16.
pub fn decide(inputs: &DecisionInputs<'_>) -> Result<FileDecision, String> {
    let plan = inputs.plan;
    let planned = inputs.planned;
    let title = inputs.title;
    let settings = inputs.settings;
    let overrides = inputs.overrides;
    if !plan.titles.iter().any(|entry| entry == planned) {
        return Err(format!("the plan holds no title {} with key {}", planned.title, planned.key));
    }
    if planned.title != title.number {
        return Err(format!(
            "planned title {} ({}) cannot be decided from scan title {}",
            planned.title, planned.key, title.number
        ));
    }
    if overrides.is_some_and(Overrides::discards) {
        return Err(format!(
            "the owner discarded the job (spec 11 Resolve collision), so title {} ({}) is not decided",
            planned.title, planned.key
        ));
    }
    // T34-R5: a title that is not wanted keeps its rip and gets no decision.
    if planned.role == PlannedRole::NotWanted {
        return Err(format!("title {} ({}) is not wanted, so nothing is filed for it", planned.title, planned.key));
    }
    // KP6-R4: an extra keeps its rip as it is. Its tracks are not judged, and the engine files it.
    if planned.role.is_extra() {
        return Err(format!("title {} ({}) is an extra, so nothing is decided for it", planned.title, planned.key));
    }
    let role = filed_role(planned, overrides)?;
    let identity = overrides.and_then(|given| given.identity).or(plan.identity.tmdb);
    let record = naming_record(inputs.record, identity)?;

    // 8.6 and 8.7, with the owner's Override tracks for this title (spec 11; Overrides holds them as entries keyed by
    // title and stream, and `audio_of` and `subtitles_of` give one title's by stream), which win over the remembered ones.
    let mut audio_facts = inputs.audio.clone();
    let mut subtitle_facts = inputs.subtitles.clone();
    // Spec 5: answers remembered for another list of streams would land on other streams, so none is applied.
    if inputs.remembered_differs {
        audio_facts.remembered = None;
        subtitle_facts.remembered = None;
    }
    // R4, 8.6 "Languages": the wanted languages of the identity the job is filed under, from its record's original
    // language whenever the record is given. The plan's were computed at planning, when the record may not have been in
    // hand (a pending TMDb lookup gives English only) or named another work (the owner's Set identity); for a record
    // present at planning this is the same set (a re-plan with the same overrides computes it too, Open point 32).
    let wanted = wanted_of(plan, record);
    let answers = settings.answers()?;
    let audio = match overrides {
        Some(given) => sound_as_said(title, &wanted, audio_facts, given, &answers),
        None => decide_audio(title, &wanted, &audio_facts, &answers),
    };
    let subtitles = match overrides {
        Some(given) => subtitles_as_said(title, &wanted, subtitle_facts, given, &answers, settings),
        None => decide_subtitles(title, &wanted, &subtitle_facts, &answers, settings),
    };
    let track_layout = layout(title, &wanted, &audio, &subtitles, &answers);

    // 8.9: the resolution label, the edition (8.4), the final path; spec 11's keep both adds the next free copy label
    // while the collision exists (phase 3 design, part 6.7; with the colliding file gone, the plain path is free).
    let resolution = title.video_height().map(|height| resolution_label(height).to_string());
    let edition = match &role {
        PlannedRole::Feature { .. } => filed_edition(plan, inputs.disc, planned.title, overrides, inputs.library),
        PlannedRole::Episode(_) | PlannedRole::NotWanted | PlannedRole::Extra { .. } => None,
    };
    // Spec 11's Resolve collision answers the plain final path the owner was shown: only an answer for this decision's
    // own plain path resolves its collision (spec 7).
    let folder = inputs.folder.filter(|folder| record.is_some_and(|record| record.identity == folder.identity));
    let plain = filing(&role, record, folder, resolution.as_deref(), edition.as_deref(), None, settings);
    let answered_collision = match (&plain.path, overrides) {
        (Some(named), Some(given)) => given.collision_for(&named.path),
        _ => None,
    };
    let mut copy = None;
    let Filing { path, notes: path_notes, unmapped } =
        if answered_collision == Some(Collision::KeepBoth) && inputs.library.path_collision {
            let label = KEEP_BOTH_COPY + inputs.library.copy_labels_taken;
            copy = Some(label);
            filing(&role, record, folder, resolution.as_deref(), edition.as_deref(), Some(label), settings)
        } else {
            plain
        };

    // 8.8: identity and title as planned, 1.00 where the owner's review covers them; track the lower of the two rules.
    let identity_reviewed = overrides.map_or(false, |given| given.identity.is_some());
    let titles_reviewed = overrides.map_or(false, |given| !given.titles.is_empty());
    let confidences = Confidences {
        identity: if identity_reviewed { REMEMBERED_CONFIDENCE } else { plan.identity_confidence },
        title: if titles_reviewed { REMEMBERED_CONFIDENCE } else { plan.title_confidence },
        track: track_confidence(&audio, &subtitles),
    };

    // 8.8's review reasons: the plan's (less those the owner's Set identity or Assign titles answers), the two rules',
    // the rip's; read_errors exactly when the rip logged some.
    let answered = |reason: &ReviewReason| {
        (identity_reviewed && matches!(reason, ReviewReason::IdentityUnknown | ReviewReason::IdentityAmbiguous))
            || (titles_reviewed
                && matches!(
                    reason,
                    ReviewReason::TitleAmbiguous
                        | ReviewReason::MultipleFeatures
                        | ReviewReason::UnnamedCut
                        | ReviewReason::TvUnmapped
                ))
    };
    let mut reasons: Vec<ReviewReason> = plan
        .reviews
        .iter()
        .filter(|reason| !answered(*reason))
        .chain(&audio.reviews)
        .chain(&subtitles.reviews)
        .chain(&inputs.rip_reviews)
        .copied()
        .filter(|reason| *reason != ReviewReason::ReadErrors)
        .collect();
    if unmapped {
        reasons.push(ReviewReason::TvUnmapped);
    }
    let unlisted = episode_unlisted(planned, &role, record, titles_reviewed);
    if unlisted.is_some() {
        reasons.push(ReviewReason::EpisodeUnlisted);
    }
    let misnumbered = episode_misnumbered(planned, &role, record, titles_reviewed);
    if misnumbered.is_some() {
        reasons.push(ReviewReason::EpisodeMisnumbered);
    }
    // A misnumbered title is not measured: its length would be compared with a wrong number.
    let length_off = match misnumbered {
        Some(_) => None,
        None => episode_length_off(planned, &role, record, titles_reviewed),
    };
    if length_off.is_some() {
        reasons.push(ReviewReason::EpisodeLengthOff);
    }
    let short = film_short(plan, planned, &role, record, overrides);
    if short.is_some() {
        reasons.push(ReviewReason::FilmTooShort);
    }
    if inputs.remembered_differs {
        reasons.push(ReviewReason::RememberedStreamsDiffer);
    }
    let resolved = matches!(answered_collision, Some(Collision::KeepBoth) | Some(Collision::Replace));
    if inputs.library.path_collision && !resolved {
        reasons.push(ReviewReason::PathCollision);
    }
    // LF-R6: only a title that would be filed asks for its folder.
    if path.is_some() && folder.is_some_and(|folder| folder.open) {
        reasons.push(ReviewReason::FolderFound);
    }
    if !inputs.read_errors.is_empty() {
        reasons.push(ReviewReason::ReadErrors);
    }
    let missing: Vec<MissingPass> =
        inputs.missing.iter().filter(|missing| missing_pass(missing).is_some()).cloned().collect();
    let unknown: Vec<(ReviewReason, &str)> = missing.iter().filter_map(missing_pass).collect();
    reasons.extend(unknown.iter().map(|(reason, _)| *reason));
    let reviews = sorted_unique(reasons);

    let mut notes: Vec<Noted> = plan.notes.iter().chain(&audio.notes).chain(&subtitles.notes).cloned().collect();
    let pass_missing =
        |detail: &str| Noted { note: Note::PassMissing, stream: None, detail: detail.to_string() };
    notes.extend(unknown.iter().map(|(_, detail)| pass_missing(detail)));
    notes.extend(path_notes);

    // 8.8's disposition; a job with no final path cannot be filed (Open point 38).
    let outcome = if path.is_some() { disposition(&confidences, &reviews, settings) } else { Disposition::NeedsReview };
    Ok(FileDecision {
        title_key: planned.key.clone(),
        audio,
        subtitles,
        layout: track_layout,
        resolution,
        edition,
        path,
        copy,
        unlisted,
        misnumbered,
        off_length: length_off,
        short,
        missing,
        confidences,
        reviews,
        notes,
        read_errors: inputs.read_errors.clone(),
        disposition: outcome,
    })
}

/// `decide_audio` with the user's answers to the tracks of `title`, and with the tracks that they left as they stood
/// (`Overrides.stays`, RP-E82). Those words ask for nothing new, so the decision is made without them first. A track
/// that is something else in it gets the user's word as an answer, and the decision is made again, until each of them
/// is what the user said. An answer from the start would do more than hold its track: it takes a place among the
/// others, and it settles what the menu left open, so that other tracks go (`tracks::audio`).
fn sound_as_said(
    title: &Title,
    wanted: &Wanted,
    facts: AudioFacts<'_>,
    given: &Overrides,
    answers: &Answers,
) -> AudioDecision {
    let mut reviewed = given.audio_of(title.number).unwrap_or_default();
    let mut stays = given.stays.audio_of(title.number);
    // One track plays first, and an answer that gives another one the place counts before one that had it.
    let is_first = |action: &AudioOverride| matches!(action, AudioOverride::Keep { default: true, .. });
    let has_first = reviewed.values().any(is_first);
    loop {
        let reviewed_now = (!reviewed.is_empty()).then_some(&reviewed);
        let decision = decide_audio(title, wanted, &AudioFacts { reviewed: reviewed_now, ..facts.clone() }, answers);
        let is_so = |stream: u32, word: &AudioOverride| {
            let kept = decision.kept.iter().find(|track| track.stream == stream);
            match word {
                AudioOverride::Keep { default, .. } => {
                    kept.is_some_and(|track| track.kind.is_none() && (track.default || !default || has_first))
                }
                AudioOverride::Commentary => kept.is_some_and(|track| track.kind == Some(SoundKind::Commentary)),
                AudioOverride::Drop => kept.is_none(),
            }
        };
        let lost: Vec<u32> = stays.iter().filter(|(stream, word)| !is_so(**stream, word)).map(|(at, _)| *at).collect();
        if lost.is_empty() {
            return decision;
        }
        for stream in lost {
            let word = match stays.remove(&stream) {
                // It stays where the rules place it, since the place it had was counted among other tracks.
                Some(AudioOverride::Keep { default, .. }) => {
                    AudioOverride::Keep { order: None, default: default && !has_first }
                }
                Some(word) => word,
                None => continue,
            };
            reviewed.insert(stream, word);
        }
    }
}

/// The same for the subtitles. An answer from the start would have the subtitles in question weighed again, which the
/// file has settled (`tracks::subtitle`, KP3-E23).
fn subtitles_as_said(
    title: &Title,
    wanted: &Wanted,
    facts: SubtitleFacts<'_>,
    given: &Overrides,
    answers: &Answers,
    settings: &Settings,
) -> SubtitleDecision {
    let mut reviewed = given.subtitles_of(title.number).unwrap_or_default();
    let mut stays = given.stays.subtitles_of(title.number);
    loop {
        let reviewed_now = (!reviewed.is_empty()).then_some(&reviewed);
        let facts = SubtitleFacts { reviewed: reviewed_now, ..facts.clone() };
        let decision = decide_subtitles(title, wanted, &facts, answers, settings);
        let is_so = |stream: u32, word: &SubtitleOverride| {
            let kept = decision.kept.iter().find(|track| track.stream == stream);
            match word {
                SubtitleOverride::Keep { role } => kept.is_some_and(|track| track.role == *role && !track.commentary),
                SubtitleOverride::Commentary => kept.is_some_and(|track| track.commentary),
                SubtitleOverride::Drop => kept.is_none(),
            }
        };
        let lost: Vec<u32> = stays.iter().filter(|(stream, word)| !is_so(**stream, word)).map(|(at, _)| *at).collect();
        if lost.is_empty() {
            return decision;
        }
        for stream in lost {
            reviewed.extend(stays.remove(&stream).map(|word| (stream, word)));
        }
    }
}

/// The languages of the work that a title is filed under: from the original language of `record`, the TMDb record that
/// names the file, else the plan's (R4, 8.6 "Languages"). The table of the measuring passes reads the same ones.
pub fn wanted_of(plan: &Plan, record: Option<&TmdbRecord>) -> Wanted {
    match record {
        Some(record) => wanted_languages(record.original_language.as_deref()),
        None => plan.wanted.clone(),
    }
}

/// What a due pass without a result raises (KP4-R7): the review reason of its tracks and what nobody knows, as the note
/// and the sheet (KP4-E18) say it. None for the menu map: one that is not made holds no job (KP4-R9).
pub(crate) fn missing_pass(missing: &MissingPass) -> Option<(ReviewReason, &'static str)> {
    match missing.pass {
        Pass::Levels => Some((
            ReviewReason::AudioReferenceUnclear,
            "the sound levels were not measured for these tracks, so a commentary could pass for the movie's sound",
        )),
        Pass::Checksums if missing.both_named => Some((
            ReviewReason::AudioReferenceUnclear,
            "two sound tracks look the same and the disc's menu names them differently, but they were not compared, \
             so each word could be about both",
        )),
        Pass::Checksums if missing.for_menu => Some((
            ReviewReason::AudioReferenceUnclear,
            "two sound tracks look the same and the disc's menu names one of them, but they were not compared, so its \
             word could be about both",
        )),
        Pass::Checksums => Some((
            ReviewReason::AudioReferenceUnclear,
            "the sound tracks were not compared, so one of them could be there twice",
        )),
        Pass::Subtitles => Some((
            ReviewReason::SubtitleAmbiguous,
            "the subtitles were not timed and read, so only their number of lines says what they are",
        )),
        Pass::MenuMap => None,
    }
}

/// Whether only passes without a result raised `reason` for this title. Then nobody found what the reason's own
/// sentence says, so that one is not true. Without the pass of the subtitles no track was timed or read, so a doubt
/// that the rules have then is that same one, and nobody found that two tracks do not match. A doubt of the levels or
/// of the disc's menu about the sound is one that was found (KP4-E18, KP4-E27).
pub fn only_unmeasured(reason: ReviewReason, decision: &FileDecision) -> bool {
    let is_found = match reason {
        ReviewReason::AudioReferenceUnclear => decision.audio.reviews.contains(&reason),
        ReviewReason::SubtitleAmbiguous => false,
        _ => true,
    };
    let mut raised = decision.missing.iter().filter_map(missing_pass);
    !is_found && raised.any(|(raised, _)| raised == reason)
}

/// The job-level step after every title of one job is decided (6.4 step 11, before the disposition gate of 6.4 step
/// 12): each decision whose final path another decision of the same job also builds gets `path_collision` (its reviews
/// sorted and unique again) and NeedsReview. Paths are compared whole and case-insensitively, separators and a trailing
/// separator aside (`settings::same_path`), since the library roots are Windows shares. Applied whatever
/// `overrides.collision` says: spec 11's Keep both and Replace resolve a collision with a file already in the library,
/// never two titles of one job; the owner settles a same-job clash with Assign titles (naming the cuts, D2, 8.4), and
/// the job reducer keeps a job held while `path_collision` is present, approved or not. A decision without a path is
/// left as it is (it is NeedsReview already, Open point 38). Covers every way two titles reach one path: two assigned
/// features or a Feature beside a "Theatrical Cut", structural rivals approved without names, two cut names that share
/// their first 32 characters, two titles planned as one episode. Spec 7 ("Path collisions add `path_collision`"), 8.9
/// ("A second copy at the same resolution and edition is a `path_collision`"), D1. Def: final review (C3, G3). Use:
/// `lazymkv-dev decide`, phase 2 (before the job's `DecisionDone`, `job::decision_done`).
pub fn same_path_reviews(decisions: &mut [FileDecision]) {
    let paths: Vec<Option<String>> =
        decisions.iter().map(|decision| decision.path.as_ref().map(|named| named.path.clone())).collect();
    for (index, decision) in decisions.iter_mut().enumerate() {
        let Some(path) = paths[index].as_deref() else {
            continue;
        };
        let shared = paths
            .iter()
            .enumerate()
            .any(|(other, found)| other != index && found.as_deref().is_some_and(|found| same_path(found, path)));
        if shared {
            let mut reviews = std::mem::take(&mut decision.reviews);
            reviews.push(ReviewReason::PathCollision);
            decision.reviews = sorted_unique(reviews);
            decision.disposition = Disposition::NeedsReview;
        }
    }
}

/// What the naming step gave: the final path when it could be built, the naming notes (8.9's compat_tag_omitted),
/// and whether an episode lacked its season or its episode numbers (8.5's tv_unmapped).
struct Filing {
    path: Option<NamedPath>,
    notes: Vec<Noted>,
    unmapped: bool,
}

/// What `episode_unlisted`, `episode_misnumbered` and `episode_length_off` hold a title against: its season's number,
/// its episode role and TMDb's answer for the season (None when the show's record does not list it). None when the
/// title is not checked. Only a title TheDiscDB mapped is: its planned role an episode with a season and at least one
/// number, not a suggestion and not remembered, in a job whose answers give no title roles (`titles_reviewed` false;
/// then `role`, the role it is filed under, is the plan's own), with the record of a show that lists a season.
fn mapped_season<'a>(
    planned: &'a PlannedTitle,
    role: &PlannedRole,
    record: Option<&'a TmdbRecord>,
    titles_reviewed: bool,
) -> Option<(u32, &'a Episode, Option<&'a TmdbSeason>)> {
    if titles_reviewed || planned.suggested || planned.remembered {
        return None;
    }
    let (PlannedRole::Episode(mapped), PlannedRole::Episode(filed)) = (&planned.role, role) else {
        return None;
    };
    let season = mapped.season.filter(|_| !mapped.episodes.is_empty() && filed == mapped)?;
    let record = record.filter(|record| record.identity.kind == TmdbKind::Tv && !record.seasons.is_empty())?;
    Some((season, mapped, record.season(season)))
}

/// T42-R1 (Z4-6): what holds a wanted title for `episode_unlisted`, or None, for the titles `mapped_season` checks. A
/// season the record does not list holds it (`listed` None); a season whose answer holds no episode (not fetched, or
/// TMDb answered 404) is not in hand and raises nothing; otherwise any number not among the answer's episodes holds it.
/// Season 0 is like any other.
fn episode_unlisted(
    planned: &PlannedTitle,
    role: &PlannedRole,
    record: Option<&TmdbRecord>,
    titles_reviewed: bool,
) -> Option<UnlistedEpisode> {
    let (season, mapped, answer) = mapped_season(planned, role, record, titles_reviewed)?;
    let mut episodes = mapped.episodes.clone();
    episodes.sort_unstable();
    let listed = match answer {
        None => None,
        Some(answer) if answer.episodes.is_empty() => return None,
        Some(answer) => {
            let numbers: Vec<u32> = answer.episodes.iter().map(|episode| episode.episode_number).collect();
            if episodes.iter().all(|number| numbers.contains(number)) {
                return None;
            }
            Some(u32::try_from(answer.episodes.len()).unwrap_or(u32::MAX))
        }
    };
    Some(UnlistedEpisode { season, episodes, listed })
}

/// PU-2: what holds a wanted title for `episode_misnumbered`, or None, for the titles `mapped_season` checks.
/// TheDiscDB's name must be that of other episodes of the season's answer (`name_verdict`). No name, a name that is the
/// title's own or no one episode's, and a season whose answer is not in hand raise nothing.
fn episode_misnumbered(
    planned: &PlannedTitle,
    role: &PlannedRole,
    record: Option<&TmdbRecord>,
    titles_reviewed: bool,
) -> Option<MisnumberedEpisode> {
    let (season, mapped, answer) = mapped_season(planned, role, record, titles_reviewed)?;
    // The numbers in TheDiscDB's order, so that each name is compared with its own number.
    let NameVerdict::Another(fitting) = name_verdict(mapped.name.as_deref(), &mapped.episodes, &answer?.episodes) else {
        return None;
    };
    let name = mapped.name.clone()?;
    let mut episodes = mapped.episodes.clone();
    episodes.sort_unstable();
    Some(MisnumberedEpisode { season, episodes, name, fitting })
}

/// PU-2: what holds a wanted title for `episode_length_off`, or None, for the titles `mapped_season` checks: its
/// planned length against the minutes the season's answer gives its numbers (`off_length`). A season whose answer is
/// not in hand raises nothing.
fn episode_length_off(
    planned: &PlannedTitle,
    role: &PlannedRole,
    record: Option<&TmdbRecord>,
    titles_reviewed: bool,
) -> Option<OffLength> {
    let (season, mapped, answer) = mapped_season(planned, role, record, titles_reviewed)?;
    off_length(season, &mapped.episodes, planned.seconds, &answer?.episodes, EPISODE_LENGTH_BAND_PERCENT)
}

/// PU-1: what holds the film for `film_too_short`, or None: `short_film` over the lengths of the plan's wanted titles
/// that are filed as the film (`filed_role`, so a title the owner ignored or did not name does not count), against the
/// running time of the movie record; a show's record raises nothing, nor does a title whose own `role` is not the
/// film's. A version of the film that an answer on what to keep leaves out (`Plan.versions_left_out`) counts beside
/// them, since TMDb's running time may be its own (KP2-R7, KP3-E35), but not where the owner's answers name the titles.
/// A title of a remembered decision is not checked while the job's answers name neither a film nor titles: earlier
/// answers that are simply applied are not checked again. A film or titles the owner names in review are checked. The
/// plan made again with title answers marks its titles remembered (T34-R6), so the flag alone does not exempt them.
fn film_short(
    plan: &Plan,
    planned: &PlannedTitle,
    role: &PlannedRole,
    record: Option<&TmdbRecord>,
    overrides: Option<&Overrides>,
) -> Option<ShortFilm> {
    if !matches!(role, PlannedRole::Feature { .. }) {
        return None;
    }
    let named = overrides.is_some_and(|given| given.identity.is_some() || !given.titles.is_empty());
    if planned.remembered && !named {
        return None;
    }
    let record = record.filter(|record| record.identity.kind == TmdbKind::Movie)?;
    let mut lengths: Vec<Option<u32>> = plan
        .wanted_titles()
        .filter(|title| matches!(filed_role(title, overrides), Ok(PlannedRole::Feature { .. })))
        .map(|title| title.seconds)
        .collect();
    if overrides.map_or(true, |given| given.titles.is_empty()) {
        lengths.extend(plan.versions_left_out.iter().map(|(_, seconds)| *seconds));
    }
    short_film(&lengths, record.runtime, FILM_SHARE_FLOOR_PERCENT)
}

/// The role the planned title is filed under (Open point 32). The owner's Assign titles, when it names any title, wins
/// whole, as Task 7's re-plan applies it (`assigned_roles`): the title's assignment, with Err for a title it ignores or
/// calls an extra and for a planned title it does not name (nothing is decided for any of them). A title it names as a
/// database gave it keeps the plan's episode, with its name while the identity is the same (`plan::kept_episode`,
/// design 8.9, phase 4 pull request 5): the plan made again under another identity holds no earlier episode name, so
/// none is kept here. Without it, the plan's role. A planned episode without a season takes the owner's season (8.5
/// "review asks for it"). Public for the engine's library read, which reads an episode's final path alone (T42-R17).
/// Changed: phase 4 pull request 2 (public).
pub fn filed_role(planned: &PlannedTitle, overrides: Option<&Overrides>) -> Result<PlannedRole, String> {
    let assigned = overrides.filter(|given| !given.titles.is_empty());
    let mut role = match assigned {
        None => planned.role.clone(),
        Some(assigned) => {
            let given = assigned.title_role(planned.title).ok_or_else(|| {
                format!(
                    "the owner's Assign titles does not name title {} ({}), so nothing is filed for it",
                    planned.title, planned.key
                )
            })?;
            if let Some(kept) = kept_episode(planned, given) {
                return Ok(PlannedRole::Episode(kept));
            }
            assigned_role(planned.title, given).ok_or_else(|| match given {
                TitleRole::Extra => format!(
                    "the owner's Assign titles calls title {} ({}) an extra, so nothing is decided for it",
                    planned.title, planned.key
                ),
                TitleRole::Feature | TitleRole::Cut { .. } | TitleRole::Episodes { .. } | TitleRole::Ignored => format!(
                    "the owner's Assign titles ignores title {} ({}), so nothing is filed for it",
                    planned.title, planned.key
                ),
            })?
        }
    };
    if let PlannedRole::Episode(episode) = &mut role {
        if episode.season.is_none() {
            episode.season = overrides.and_then(|given| given.season);
        }
    }
    Ok(role)
}

/// Spec 11's Assign titles as a planned role: a feature or named cut through `plan::assigned_feature` (the one mapping,
/// which Task 7's re-plan also calls), or episodes (with no name of their own, as Task 7's `assigned_entries` builds
/// them; `episode_name` then takes TMDb's); None for Ignored and Extra. `filed_role` calls it only when the title keeps
/// no episode of the plan's (`plan::kept_episode`).
fn assigned_role(number: u32, role: &TitleRole) -> Option<PlannedRole> {
    if let Some(feature) = assigned_feature(number, role) {
        return Some(PlannedRole::Feature { edition: feature.edition, theatrical: feature.theatrical });
    }
    match role {
        TitleRole::Episodes { season, episodes } => {
            Some(PlannedRole::Episode(Episode { season: Some(*season), episodes: episodes.clone(), name: None }))
        }
        TitleRole::Feature | TitleRole::Cut { .. } | TitleRole::Ignored | TitleRole::Extra => None,
    }
}

/// The record naming may use (8.9 "Title and year always come from the same TMDb record as the ID"): the given record
/// when it is the identity's; None without a record or without an identity; Err for a record of another identity.
fn naming_record<'r>(
    record: Option<&'r TmdbRecord>,
    identity: Option<TmdbIdentity>,
) -> Result<Option<&'r TmdbRecord>, String> {
    match (record, identity) {
        (Some(record), Some(identity)) if record.identity == identity => Ok(Some(record)),
        (Some(record), Some(identity)) => Err(format!(
            "the TMDb record is {} {} but the job's identity is {} {}: title and year come from the identity's own \
             record (spec 8.9)",
            record.identity.kind.as_str(),
            record.identity.id,
            identity.kind.as_str(),
            identity.id
        )),
        _ => Ok(None),
    }
}

/// 8.4's edition name of feature `number` as filed: `edition_names` over the job's features with the library facts of
/// decide time, then `edition_label` (sanitised, 32 characters; an empty label is no edition).
fn filed_edition(
    plan: &Plan,
    disc: &Disc,
    number: u32,
    overrides: Option<&Overrides>,
    library: &LibraryFacts,
) -> Option<String> {
    let features = job_features(plan, disc, overrides);
    let index = features.iter().position(|feature| feature.title == number)?;
    let name = edition_names(&features, library).into_iter().nth(index).flatten()?;
    let label = edition_label(&name);
    if label.is_empty() {
        None
    } else {
        Some(label)
    }
}

/// The job's features and cuts for 8.4 (choice 2). The owner's Assign titles, when it names any title, wins whole: its
/// features and cuts in title order through `plan::assigned_feature`, as Task 7's `assigned_entries` builds them. Else the
/// plan's features in plan order (for rule 1, TheDiscDB's main movies, then each Java-labelled cut it does not list, OR5),
/// each with Task 7's filed name and the planner's theatrical flag (`PlannedRole::Feature.theatrical`): an unnamed cut
/// (the cases are listed at `movie::Feature.theatrical`, ruling J11) or a structural rival is not theatrical, so it
/// keeps no edition until the owner names it (8.4), even as the plan's only feature. An assigned title the scan lacks
/// is left out, as Task 7's `assigned_entries` leaves it out (Open point 32).
fn job_features(plan: &Plan, disc: &Disc, overrides: Option<&Overrides>) -> Vec<Feature> {
    if let Some(titles) = overrides.map(|given| &given.titles).filter(|titles| !titles.is_empty()) {
        // A title the scan lacks is left out, as Task 7's assigned_entries leaves it out (Open point 32).
        return titles
            .iter()
            .filter(|entry| disc.titles.contains_key(&entry.title))
            .filter_map(|entry| assigned_feature(entry.title, &entry.role))
            .collect();
    }
    plan.titles
        .iter()
        .filter_map(|entry| match &entry.role {
            PlannedRole::Feature { edition, theatrical } => Some(Feature {
                title: entry.title,
                edition: edition.clone(),
                theatrical: *theatrical,
                siblings: Vec::new(),
                unpicked: Vec::new(),
            }),
            PlannedRole::Episode(_) | PlannedRole::NotWanted | PlannedRole::Extra { .. } => None,
        })
        .collect()
}

/// The final path of 8.9 for the role: a feature through `movie_path` under settings.movies_root (needs a movie record
/// and a resolution), an episode through `tv_path` under settings.tv_root (needs a show record, a season and an episode
/// number; without the last two it is unmapped, 8.5). A blank root (no path component, `settings::configured_root`) is
/// a root not set: no path is built, so the job is held rather than filed relative to the engine's working folder. A record of the other kind builds no path: TMDb's two kinds number
/// their records separately (8.1), so a movie's ID would name a show folder, or a show's ID a movie folder (choice 1).
/// `folder` is what the look at the library gave for the record's work: the path is in the folder in use, with a show's
/// own season folder, and in the namer's own while the question is open or when the answer is a new one (LF-R6, LF-R9).
fn filing(
    role: &PlannedRole,
    record: Option<&TmdbRecord>,
    folder: Option<&WorkFolder>,
    resolution: Option<&str>,
    edition: Option<&str>,
    copy: Option<u32>,
    settings: &Settings,
) -> Filing {
    let unbuilt = |unmapped: bool| Filing { path: None, notes: Vec::new(), unmapped };
    let in_use = folder.filter(|folder| !folder.open).and_then(|folder| Some((folder, folder.using.as_deref()?)));
    match role {
        PlannedRole::Feature { .. } => match (record, configured_root(settings.movies_root.as_deref()), resolution) {
            (Some(record), Some(root), Some(resolution)) if record.identity.kind == TmdbKind::Movie => {
                let folder = in_use.map(|(_, name)| name);
                let (path, notes) = movie_path_in(folder, root, &record.work(), resolution, edition, copy, settings);
                Filing { path: Some(path), notes, unmapped: false }
            }
            _ => unbuilt(false),
        },
        PlannedRole::Episode(episode) => {
            let season = match episode.season {
                Some(season) if !episode.episodes.is_empty() => season,
                _ => return unbuilt(true),
            };
            match (record, configured_root(settings.tv_root.as_deref())) {
                (Some(record), Some(root)) if record.identity.kind == TmdbKind::Tv => {
                    let name = episode_name(episode, season, record);
                    let folder =
                        in_use.map(|(folder, name)| (name, folder.seasons.get(&season).map(String::as_str)));
                    let (work, episodes) = (record.work(), &episode.episodes);
                    let (path, notes) =
                        tv_path_in(folder, root, &work, season, episodes, name.as_deref(), copy, settings);
                    Filing { path: Some(path), notes, unmapped: false }
                }
                _ => unbuilt(false),
            }
        }
        PlannedRole::NotWanted | PlannedRole::Extra { .. } => unbuilt(false),
    }
}

/// The final path of the title of `decided`, filed under `role`, with the copy number `copy`: `filing` with the
/// resolution and the edition that the decision found, so that a name said beforehand is the one `decide` gives. Def:
/// the review page's answers, task 5. Use: `review_doc::path_as_copy`.
pub(crate) fn path_with_copy(
    decided: &FileDecision,
    role: &PlannedRole,
    record: Option<&TmdbRecord>,
    folder: Option<&WorkFolder>,
    copy: Option<u32>,
    settings: &Settings,
) -> Option<NamedPath> {
    let (resolution, edition) = (decided.resolution.as_deref(), decided.edition.as_deref());
    filing(role, record, folder, resolution, edition, copy, settings).path
}

/// The episode title of 8.9: the plan's (TheDiscDB's item title), else TMDb's name of the episode when the title holds
/// exactly one episode; none for a multi-episode title without a name of its own.
fn episode_name(episode: &Episode, season: u32, record: &TmdbRecord) -> Option<String> {
    if episode.name.is_some() {
        return episode.name.clone();
    }
    let [only] = episode.episodes.as_slice() else {
        return None;
    };
    record.season(season)?.episodes.iter().find(|candidate| candidate.episode_number == *only)?.name.clone()
}

/// What `remember` reads beside a job's decisions and answers: the file before it, and who decided what (the
/// what-to-keep design, part 9.1). `asked` and `named` hold those of all reviews of the job; of two words for one ID
/// the later counts. They say who decided, not what: an entry's action always comes from the decision, so a word that
/// contradicts it changes nothing (KP3-E12). Only "default" is read out of `named` (KP3-R14).
#[derive(Clone, Debug, Default)]
pub struct Made<'a> {
    /// The remembered decision the job's plan applied, if any (T33-R12).
    pub earlier: Option<&'a Remembered>,
    /// The group of answers in the job's own settings. None for a job from before the questions on what to keep, whose
    /// file is the one it always wrote.
    pub keep: Option<&'a Keep>,
    /// The IDs of the items that the job's reviews asked about (`review_doc::asked_items`).
    pub asked: BTreeSet<String>,
    /// The IDs the user named in them, each with the word (`review_doc::Answers.named`).
    pub named: BTreeMap<String, String>,
}

impl Made<'_> {
    /// Whether the user was asked about the item `id` or named it.
    fn decided(&self, id: &str) -> bool {
        self.asked.contains(id) || self.named.contains_key(id)
    }

    /// The mark of an entry: none without a group.
    fn by(&self, user: bool) -> Option<By> {
        self.keep.map(|_| if user { By::User } else { By::Rules })
    }
}

/// Spec 11 "Remember": the decisions of a reviewed job as a remembered-decisions file: the identity
/// (overrides.identity, else plan.identity.tmdb; Err without one), the titles as RememberedTitles (source file, attribute
/// 24, segment map, seconds, role, and the title's own track overrides): the owner's Assign titles whole, in title order
/// (Ignored included, a title the scan lacks left out), when it names any title, else every planned title under its
/// planned role (Err for an episode without a season or episode numbers, and for a feature without an edition that the
/// planner did not flag theatrical: an unnamed cut or a structural rival the owner must name first, 8.4, even as the
/// plan's only feature). The owner's Assign titles is stored as the decision and a re-plan apply it (whole: a planned
/// title it does not name is not remembered, and a title it names that the scan lacks is left out); an unnamed feature
/// is not `TitleRole::Feature`, which means the theatrical or main cut and would come back as the theatrical cut. Every
/// remembered title, an ignored one included, keeps the list of its scan title's audio and subtitle stream signatures
/// (`RememberedTitle.streams`, the remembered-stream-list design). An extra is never remembered, whether the plan or an
/// answer calls the title one: the rule finds it again on the disc's next rip (KP6-R10). Each decision's kept and
/// dropped audio and subtitle streams become override entries of its own title, keyed by `remembered::signature` within
/// that title, so two titles that decide streams of one signature differently each keep their own decision (spec 5:
/// "for each title ... its audio and subtitle overrides"): a kept audio track is `Keep` with its 0-based final position
/// and its default flag, a dropped one `Drop` (or `Commentary` when the owner marked it so); a kept subtitle track is
/// `Keep` with its role, or `Commentary` when it is known to be one, a dropped one `Drop` (or `Commentary` when the
/// owner marked it so); kept tracks first in final order, then the dropped ones. A remembered title without a decision
/// (Ignored) has no override. Err for a job without an identity, a planned episode without a season or episode numbers,
/// an unnamed planned cut, a title without a duration, a decision whose key is not in the plan or whose title the
/// remembered titles do not hold, or a stream its scan title lacks. `made.earlier` is the remembered decision the job's
/// plan applied, if any (T33-R12), read as this job read it (`Remembered::under`). A dropped audio or subtitle stream
/// the owner's answers do not name is stored as `Commentary` when that file marked it so and its track answers applied
/// to the title (`track_answers` gives `Given`). When the owner's answers name no title, each title of that file that
/// was `Ignored` and that matches no scan title this file already holds is kept as it was, after the planned titles.
/// Spec 5, 11. Def: T13. Use: phase 2.
///
/// For a job with a group of answers (`made.keep`) the file holds the group and says who decided (the what-to-keep
/// design, part 9.1; plan 3). A track is the user's when an answer of this job names it, when it was asked about or
/// named in a review, or when an entry of the user's in the earlier file applied to it. The list of titles is the
/// user's when an answer names a title or the season, or when a title was asked about or named. Else a list that the
/// plan took from the earlier file keeps that file's mark, or stays without one (KP3-E13). All else is by the rules.
/// Some tracks have no entry, so that the same marks decide them again: a kept sound track with a `kind`, unless it is
/// a commentary and the user's (KP3-R8), and, unless the user decided on it, a subtitle track left out for its kind
/// (KP2-E16) and a sound track left out as not the first of its language or as a second copy (KP3-E16). Err, too, for
/// a group with an open question.
pub fn remember(
    fingerprint: &str,
    disc: &Disc,
    plan: &Plan,
    decisions: &[FileDecision],
    overrides: &Overrides,
    made: &Made<'_>,
) -> Result<Remembered, String> {
    let tmdb = overrides.identity.or(plan.identity.tmdb).ok_or_else(|| {
        "the job has no TMDb identity to remember: set its identity first (spec 11 Remember)".to_string()
    })?;
    // The earlier file as this job read it, and what the user decided in it.
    let now = made.keep.map_or_else(|| Ok(Answers::before_choices(&Settings::default())), answers_of)?;
    let earlier = made.earlier.map(|earlier| earlier.under(&now, disc, &plan.wanted));
    let of_the_user = earlier.as_ref().map(|earlier| earlier.of_the_user(disc, &plan.wanted));

    // The titles (spec 5): the owner's Assign titles, when it names any title, whole and in title order (Ignored
    // included), as the decision and a re-plan apply it; else every planned title under its planned role. Each is kept
    // with its scan title number, so the decisions' overrides join their own title.
    let mut titles: Vec<(u32, RememberedTitle)> = Vec::new();
    if overrides.titles.is_empty() {
        for planned in plan.titles.iter().filter(|planned| !planned.role.is_extra()) {
            // A title that is not wanted is stored as Ignored, so it never reaches this sentence.
            let role = stored_role(&planned.role, overrides.season).ok_or_else(|| match &planned.role {
                PlannedRole::Feature { .. } | PlannedRole::NotWanted | PlannedRole::Extra { .. } => format!(
                    "planned title {} ({}) is a cut without an edition name to remember: name it first (spec 8.4)",
                    planned.title, planned.key
                ),
                PlannedRole::Episode(_) => format!(
                    "planned title {} ({}) has no season and episode numbers to remember: assign them first (spec 8.5)",
                    planned.title, planned.key
                ),
            })?;
            titles.push((planned.title, remembered_title(disc.title(planned.title)?, role)?));
        }
    } else {
        // A title the scan lacks is left out, as the decision and Task 7's re-plan leave it out (choice 9).
        let in_the_scan = overrides.titles.iter().filter(|assigned| disc.titles.contains_key(&assigned.title));
        for assigned in in_the_scan.filter(|assigned| assigned.role != TitleRole::Extra) {
            titles.push((assigned.title, remembered_title(disc.title(assigned.title)?, assigned.role.clone())?));
        }
    }

    // Each decision's actions, keyed by signature within its own title (spec 5).
    for decision in decisions {
        let planned = plan
            .titles
            .iter()
            .find(|entry| entry.key == decision.title_key)
            .ok_or_else(|| format!("decision {} is not a title of the plan", decision.title_key))?;
        let title = disc.title(planned.title)?;
        let stored = titles
            .iter_mut()
            .find(|(number, _)| *number == planned.title)
            .map(|(_, stored)| stored)
            .ok_or_else(|| {
                format!(
                    "decision {} is for title {}, which the remembered titles do not hold",
                    decision.title_key, planned.title
                )
            })?;
        let reviewed_audio = overrides.audio_of(planned.title).unwrap_or_default();
        let reviewed_subtitles = overrides.subtitles_of(planned.title).unwrap_or_default();
        let (earlier_audio, earlier_subtitles) = applied(earlier.as_deref(), disc, title);
        let (users_audio, users_subtitles) = applied(of_the_user.as_ref(), disc, title);
        // Whether the user decided on a track.
        let audio_id = |stream: u32| format!("{} audio {stream}", planned.key);
        let audio_by_user = |stream: u32| {
            reviewed_audio.contains_key(&stream)
                || users_audio.contains_key(&stream)
                || made.decided(&audio_id(stream))
        };
        let subtitle_by_user = |stream: u32| {
            reviewed_subtitles.contains_key(&stream)
                || users_subtitles.contains_key(&stream)
                || made.decided(&format!("{} sub {stream}", planned.key))
        };
        // Whether the user's word for a track is "default": this job's, else the earlier file's (KP3-R14).
        let is_default = |action: Option<&AudioOverride>| {
            matches!(action, Some(AudioOverride::Keep { default: true, .. }))
        };
        let user_said_default = |stream: u32| {
            match (reviewed_audio.get(&stream), made.named.get(&audio_id(stream))) {
                (None, None) => is_default(users_audio.get(&stream).copied()),
                (answer, word) => is_default(answer) || word.is_some_and(|word| word == "default"),
            }
        };
        for (order, track) in decision.audio.kept.iter().enumerate() {
            let user = audio_by_user(track.stream);
            let action = match track.kind {
                None => AudioOverride::Keep {
                    order: Some(order as u32),
                    default: track.default && (made.keep.is_none() || !user || user_said_default(track.stream)),
                },
                Some(SoundKind::Commentary) if user => AudioOverride::Commentary,
                Some(_) => continue,
            };
            let signature = stream_signature(title, track.stream)?;
            stored.audio.push(AudioOverrideEntry { signature, action, by: made.by(user) });
        }
        for (stream, why) in &decision.audio.dropped {
            let user = audio_by_user(*stream);
            // The same answers decide it again, and it comes back when the track before it goes (KP3-E16).
            if made.keep.is_some() && !user && matches!(why, AudioDrop::NotFirst | AudioDrop::Duplicate { .. }) {
                continue;
            }
            // The owner's answer of this job comes first; a stream it does not name stays commentary when the earlier
            // file marked it so (T33-R12).
            let action = match (reviewed_audio.get(stream), earlier_audio.get(stream)) {
                (Some(AudioOverride::Commentary), _) | (None, Some(AudioOverride::Commentary)) => {
                    AudioOverride::Commentary
                }
                _ => AudioOverride::Drop,
            };
            let signature = stream_signature(title, *stream)?;
            stored.audio.push(AudioOverrideEntry { signature, action, by: made.by(user) });
        }
        for track in &decision.subtitles.kept {
            // The word, not the role, so that the general answer for special subtitles still counts for a later rip
            // (the what-to-keep design, part 9.1).
            let action = if track.commentary {
                SubtitleOverride::Commentary
            } else {
                SubtitleOverride::Keep { role: track.role }
            };
            let signature = stream_signature(title, track.stream)?;
            let by = made.by(subtitle_by_user(track.stream));
            stored.subtitles.push(SubtitleOverrideEntry { signature, action, by });
        }
        for (stream, why) in &decision.subtitles.dropped {
            let user = subtitle_by_user(*stream);
            // The same marks decide it again, and it comes back when its other kind goes (KP2-E16).
            if *why == SubtitleDrop::NotThatKind && !user {
                continue;
            }
            // As for sound: this job's answer first, then the earlier file's word.
            let action = match (reviewed_subtitles.get(stream), earlier_subtitles.get(stream)) {
                (Some(SubtitleOverride::Commentary), _) | (None, Some(SubtitleOverride::Commentary)) => {
                    SubtitleOverride::Commentary
                }
                _ => SubtitleOverride::Drop,
            };
            let signature = stream_signature(title, *stream)?;
            stored.subtitles.push(SubtitleOverrideEntry { signature, action, by: made.by(user) });
        }
    }
    // The titles the earlier file ignored stay ignored, unless this file already holds that title (T33-R12). With the
    // owner's own answer for which titles to file, nothing is carried over.
    let carried: Vec<RememberedTitle> = match &earlier {
        Some(earlier) if overrides.titles.is_empty() => earlier
            .titles
            .iter()
            .filter(|old| old.role == TitleRole::Ignored)
            .filter(|old| {
                !titles
                    .iter()
                    .any(|(number, _)| disc.titles.get(number).is_some_and(|scanned| match_title(old, scanned)))
            })
            .cloned()
            .collect(),
        _ => Vec::new(),
    };
    // Who chose the titles. A planned title is `remembered` here only from the earlier file: no answer names one.
    let about_a_title = |id: &String| id.ends_with(" title") || id.ends_with(" episode");
    let titles_by_user = !overrides.titles.is_empty()
        || overrides.season.is_some()
        || made.asked.iter().chain(made.named.keys()).any(about_a_title);
    let earlier_list = made.earlier.filter(|_| plan.titles.iter().any(|planned| planned.remembered));
    let titles_by = match earlier_list {
        // The earlier list keeps its mark, and one without a mark stays without one (KP3-E13).
        Some(earlier) if !titles_by_user => made.keep.and(earlier.by),
        _ => made.by(titles_by_user),
    };
    Ok(Remembered {
        fingerprint: fingerprint.to_string(),
        tmdb,
        titles: titles.into_iter().map(|(_, stored)| stored).chain(carried).collect(),
        by: titles_by,
        keep: made.keep.cloned(),
    })
}

/// The entries of `file` for the sound and the subtitle streams of `title`, by stream number, only where they apply
/// (the second-rip rule: `TrackAnswers::Given`).
fn applied<'a>(
    file: Option<&'a Remembered>,
    disc: &Disc,
    title: &Title,
) -> (BTreeMap<u32, &'a AudioOverride>, BTreeMap<u32, &'a SubtitleOverride>) {
    match file.map(|file| track_answers(file, disc, title.number)) {
        Some(TrackAnswers::Given(found)) => {
            (apply_audio(&found.audio, &title.streams), apply_subtitles(&found.subtitles, &title.streams))
        }
        _ => (BTreeMap::new(), BTreeMap::new()),
    }
}

/// A planned role as spec 5 stores it: the theatrical or main feature (`TitleRole::Feature`, a feature without an
/// edition the planner flagged theatrical), a cut with its edition name ("Theatrical Cut" included), or the episodes with
/// the episode's season, else the owner's season. None for a feature without an edition the planner did not flag
/// theatrical (an unnamed cut or a structural rival, 8.3 and 8.4: `TitleRole::Feature` means the theatrical or main
/// cut, and Task 7 would plan it back as the theatrical cut), for an episode without a season or without an episode
/// number, and for an extra, which is never remembered.
fn stored_role(role: &PlannedRole, season: Option<u32>) -> Option<TitleRole> {
    match role {
        PlannedRole::Feature { edition: None, theatrical: false } => None,
        PlannedRole::Feature { edition: None, theatrical: true } => Some(TitleRole::Feature),
        PlannedRole::Feature { edition: Some(edition), .. } => Some(TitleRole::Cut { edition: edition.clone() }),
        PlannedRole::NotWanted => Some(TitleRole::Ignored),
        PlannedRole::Extra { .. } => None,
        PlannedRole::Episode(episode) => {
            let season = episode.season.or(season)?;
            if episode.episodes.is_empty() {
                return None;
            }
            Some(TitleRole::Episodes { season, episodes: episode.episodes.clone() })
        }
    }
}

/// Spec 5's "for each title its source file, segment map, duration, role", with attribute 24 for a DVD (Review Focus 1)
/// and the list of the scan title's audio and subtitle stream signatures (`remembered::stream_list`), which a later
/// scan's title must list again for the track overrides to apply (the remembered-stream-list design).
fn remembered_title(title: &Title, role: TitleRole) -> Result<RememberedTitle, String> {
    let seconds =
        title.seconds.ok_or_else(|| format!("title {} has no duration (attribute 9) to remember", title.number))?;
    Ok(RememberedTitle {
        source_file: title.source_file.clone(),
        dvd_title: title.dvd_title.clone(),
        segment_map: title.segment_map.clone(),
        seconds,
        role,
        streams: Some(stream_list(&title.streams)),
        audio: Vec::new(),
        subtitles: Vec::new(),
    })
}

/// The signature of the title's stream `stream` (a scan stream number), through `remembered::signature`.
fn stream_signature(title: &Title, stream: u32) -> Result<StreamSignature, String> {
    let index = title
        .streams
        .iter()
        .position(|candidate| candidate.number == stream)
        .ok_or_else(|| format!("title {} has no stream {}", title.number, stream))?;
    Ok(signature(&title.streams, index))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use serde_json::{json, Value};

    use crate::codec::Family;
    use crate::disc::{disc, StreamKind};
    use crate::folders::{FolderHow, FoundFolder, WORK_FOLDER_FORMAT};
    use crate::keep::{todays_answers, Keep, SubtitleLanguages};
    use crate::lookup::tmdb::{TmdbEpisode, TmdbSeason};
    use crate::lookup::{Identity, IdentityStep, Kind, RuntimeFacts};
    use crate::plan::extras::ExtraKind;
    use crate::plan::movie::{is_theatrical, TitleRule};
    use crate::plan::{title_key, KindSource, Mode, PlanEvidence};
    use crate::remembered::{
        apply_audio, apply_subtitles, apply_titles, matched_titles, stream_list, AudioTrackOverride, CollisionAnswer,
        SubtitleTrackOverride, TitleOverrideEntry,
    };
    use crate::robot::parse;
    use crate::settings::EditionStyle;
    use crate::testsupport::scan_text;
    use crate::tracks::subtitle::{SubtitleCase, SubtitleDrop};
    use crate::tracks::SubtitleRole;

    /// An audio decision that keeps nothing, at `confidence` (only the confidence reaches the track confidence).
    fn audio_at(confidence: f64) -> AudioDecision {
        AudioDecision {
            kept: Vec::new(),
            dropped: Vec::new(),
            reference: None,
            verdict_reference: None,
            notes: Vec::new(),
            reviews: Vec::new(),
            confidence,
            description_alignment: None,
            menu: Vec::new(),
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            doubted_by_menu: false,
        }
    }

    /// A subtitle decision that keeps nothing, in `case` at `confidence`.
    fn subtitles_at(case: SubtitleCase, confidence: f64) -> SubtitleDecision {
        SubtitleDecision {
            kept: Vec::new(),
            dropped: Vec::new(),
            set_aside: Vec::new(),
            full: Vec::new(),
            groups: Vec::new(),
            dialogue_group: None,
            dialogue_pick: None,
            pairs: Vec::new(),
            case,
            confidence,
            notes: Vec::new(),
            reviews: Vec::new(),
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            called_commentary: Vec::new(),
        }
    }

    fn at(identity: f64, title: f64, track: f64) -> Confidences {
        Confidences { identity, title, track }
    }

    #[test]
    fn the_track_confidence_is_the_subtitles_090_when_one_full_english_track_is_below_the_audios_095() {
        assert_eq!(track_confidence(&audio_at(0.95), &subtitles_at(SubtitleCase::OneFull, 0.90)), 0.90);
    }

    #[test]
    fn the_track_confidence_is_the_subtitles_085_when_alignment_decided_between_full_tracks() {
        assert_eq!(track_confidence(&audio_at(0.95), &subtitles_at(SubtitleCase::Alignment, 0.85)), 0.85);
    }

    #[test]
    fn the_track_confidence_is_the_subtitles_060_when_subtitle_ambiguous_was_raised() {
        assert_eq!(track_confidence(&audio_at(0.95), &subtitles_at(SubtitleCase::Ambiguous, 0.60)), 0.60);
    }

    #[test]
    fn the_track_confidence_is_095_when_flags_or_descriptions_decided_every_subtitle_track() {
        assert_eq!(track_confidence(&audio_at(0.95), &subtitles_at(SubtitleCase::FlagsOrDescriptions, 0.95)), 0.95);
    }

    #[test]
    fn the_track_confidence_is_095_when_the_title_has_no_english_subtitle_stream() {
        assert_eq!(track_confidence(&audio_at(0.95), &subtitles_at(SubtitleCase::NoEnglish, 0.95)), 0.95);
    }

    #[test]
    fn the_track_confidence_is_the_audios_095_when_every_subtitle_stream_is_overridden() {
        assert_eq!(track_confidence(&audio_at(0.95), &subtitles_at(SubtitleCase::OneFull, 1.00)), 0.95);
    }

    #[test]
    fn the_track_confidence_is_100_only_when_audio_and_subtitles_are_both_covered_by_overrides() {
        assert_eq!(track_confidence(&audio_at(1.00), &subtitles_at(SubtitleCase::OneFull, 1.00)), 1.00);
        assert_eq!(track_confidence(&audio_at(1.00), &subtitles_at(SubtitleCase::OneFull, 0.90)), 0.90);
    }

    #[test]
    fn a_job_with_no_review_reason_and_every_confidence_at_the_default_085_files_automatically() {
        let settings = Settings::default();
        assert_eq!(settings.auto_threshold, 0.85);
        assert_eq!(disposition(&at(0.85, 0.85, 0.85), &[], &settings), Disposition::AutoFile);
        assert_eq!(disposition(&at(1.00, 0.98, 0.95), &[], &settings), Disposition::AutoFile);
    }

    #[test]
    fn an_identity_confidence_below_085_holds_the_job() {
        assert_eq!(disposition(&at(0.84, 0.98, 0.95), &[], &Settings::default()), Disposition::NeedsReview);
    }

    #[test]
    fn a_title_confidence_below_085_holds_the_job() {
        assert_eq!(disposition(&at(0.95, 0.84, 0.95), &[], &Settings::default()), Disposition::NeedsReview);
    }

    #[test]
    fn a_track_confidence_below_085_holds_the_job() {
        assert_eq!(disposition(&at(0.95, 0.98, 0.84), &[], &Settings::default()), Disposition::NeedsReview);
    }

    #[test]
    fn every_review_reason_holds_the_job_whatever_its_confidences() {
        let settings = Settings::default();
        for reason in ReviewReason::ALL {
            assert_eq!(
                disposition(&at(1.00, 1.00, 1.00), &[reason], &settings),
                Disposition::NeedsReview,
                "{} must hold the job (8.8)",
                reason.as_str()
            );
        }
    }

    #[test]
    fn an_auto_threshold_of_095_holds_a_job_at_090_and_files_one_at_095() {
        let settings = Settings { auto_threshold: 0.95, ..Settings::default() };
        assert_eq!(disposition(&at(0.95, 0.98, 0.90), &[], &settings), Disposition::NeedsReview);
        assert_eq!(disposition(&at(0.95, 0.98, 0.95), &[], &settings), Disposition::AutoFile);
    }

    #[test]
    fn confidences_and_dispositions_serialise_with_the_spec_spellings() {
        let value = serde_json::to_value(at(0.95, 0.98, 0.90)).unwrap();
        assert_eq!(value, json!({"identity": 0.95, "title": 0.98, "track": 0.90}));
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["identity", "title", "track"]);
        assert_eq!(serde_json::to_value(Disposition::AutoFile).unwrap(), json!("auto_file"));
        assert_eq!(serde_json::to_value(Disposition::NeedsReview).unwrap(), json!("needs_review"));
        assert_eq!(Disposition::AutoFile.as_str(), "auto_file");
        assert_eq!(Disposition::NeedsReview.as_str(), "needs_review");
        assert_eq!(Disposition::ALL, [Disposition::AutoFile, Disposition::NeedsReview]);
        let back: Disposition = serde_json::from_value(json!("needs_review")).unwrap();
        assert_eq!(back, Disposition::NeedsReview);
    }

    #[test]
    fn a_disposition_parses_from_its_spelling_and_from_nothing_else() {
        for value in Disposition::ALL {
            assert_eq!(value.as_str().parse::<Disposition>(), Ok(value));
        }
        assert_eq!(
            "AutoFile".parse::<Disposition>(),
            Err("'AutoFile' is not a disposition (auto_file, needs_review)".to_string())
        );
        assert!("held".parse::<Disposition>().is_err());
        assert!("".parse::<Disposition>().is_err());
    }

    const MOVIES: &str = r"\\nas\media\Movies";
    const SHOWS: &str = r"\\nas\media\Shows";
    const FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 12345 };
    const OFFICE: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 2316 };
    const SCRAMBLED: &str = "Scsi error - ILLEGAL REQUEST:READ OF SCRAMBLED SECTOR WITHOUT AUTHENTICATION";

    const UHD_VIDEO: &[(u32, &str)] =
        &[(1, "Video"), (5, "V_MPEGH/ISO/HEVC"), (6, "MpegH"), (7, "MpegH HEVC Main10@L5.1"), (19, "3840x2160")];
    const HD_VIDEO: &[(u32, &str)] =
        &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1"), (19, "1920x1080")];
    const DVD_VIDEO: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG2"), (6, "Mpeg2"), (7, "Mpeg2"), (19, "720x480")];
    const ENG_DTS_HD_MA_6CH: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_DTS"), (6, "DTS-HD MA"), (7, "DTS-HD Master Audio"), (14, "6")];
    const ENG_AC3_6CH: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "640 Kb/s"), (14, "6")];
    const SPA_AC3_2CH: &[(u32, &str)] =
        &[(1, "Audio"), (3, "spa"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "192 Kb/s"), (14, "2")];
    const ENG_PGS: &[(u32, &str)] = &[(1, "Subtitles"), (3, "eng"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];
    const SPA_PGS: &[(u32, &str)] = &[(1, "Subtitles"), (3, "spa"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];
    const ENG_VOBSUB: &[(u32, &str)] = &[(1, "Subtitles"), (3, "eng"), (5, "S_VOBSUB"), (7, "Dvd Subtitles")];

    /// The film's UHD Blu-ray: titles 0 and 1 two cuts (UHD video, English DTS-HD MA 5.1, English PGS), title 2 a
    /// Blu-ray title with Spanish tracks beside the English ones, title 3 one whose only audio is Spanish, title 4 one
    /// without a duration (attribute 9).
    fn film_disc() -> Disc {
        let cut: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_DTS_HD_MA_6CH), (2, ENG_PGS)];
        let mixed: &[(u32, &[(u32, &str)])] =
            &[(0, HD_VIDEO), (1, ENG_AC3_6CH), (2, SPA_AC3_2CH), (3, ENG_PGS), (4, SPA_PGS)];
        let spanish: &[(u32, &[(u32, &str)])] = &[(0, HD_VIDEO), (1, SPA_AC3_2CH), (2, ENG_PGS)];
        let t0: &[(u32, &str)] =
            &[(2, "Film"), (8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00800.mpls"), (26, "1,2,3")];
        let t1: &[(u32, &str)] =
            &[(2, "Film"), (8, "26"), (9, "2:06:10"), (11, "42000000000"), (16, "00801.mpls"), (26, "1,2,4")];
        let t2: &[(u32, &str)] = &[(8, "20"), (9, "1:40:00"), (11, "30000000000"), (16, "00802.mpls"), (26, "5")];
        let t3: &[(u32, &str)] = &[(8, "18"), (9, "1:35:00"), (11, "28000000000"), (16, "00803.mpls"), (26, "6")];
        let t4: &[(u32, &str)] = &[(8, "1"), (11, "1000000"), (16, "00804.mpls"), (26, "7")];
        let text = scan_text(
            &[(1, "Blu-ray disc"), (2, "Film"), (32, "FILM")],
            &[(0, t0, cut), (1, t1, cut), (2, t2, mixed), (3, t3, spanish), (4, t4, cut)],
        );
        disc(&parse(&text)).unwrap()
    }

    /// A Blu-ray of three episode titles (HD video, English Dolby Digital 5.1, English PGS).
    fn office_disc() -> Disc {
        let streams: &[(u32, &[(u32, &str)])] = &[(0, HD_VIDEO), (1, ENG_AC3_6CH), (2, ENG_PGS)];
        let t0: &[(u32, &str)] = &[(8, "6"), (9, "0:21:37"), (11, "4800000000"), (16, "00001.mpls"), (26, "1")];
        let t1: &[(u32, &str)] = &[(8, "6"), (9, "0:21:30"), (11, "4700000000"), (16, "00002.mpls"), (26, "2")];
        let t3: &[(u32, &str)] = &[(8, "12"), (9, "0:43:05"), (11, "9500000000"), (16, "00004.mpls"), (26, "4")];
        let text = scan_text(
            &[(1, "Blu-ray disc"), (2, "EXAMPLE SHOW S3D3"), (32, "EXAMPLE SHOW S3D3")],
            &[(0, t0, streams), (1, t1, streams), (3, t3, streams)],
        );
        disc(&parse(&text)).unwrap()
    }

    /// A DVD of two titles that share the segment map "1" and the duration 1:38:12 (Review Focus 1): no attribute 16,
    /// attribute 24 "01" and "02", so only attribute 24 tells them apart.
    fn dvd_disc() -> Disc {
        let streams: &[(u32, &[(u32, &str)])] = &[(0, DVD_VIDEO), (1, ENG_AC3_6CH), (2, ENG_VOBSUB)];
        let t0: &[(u32, &str)] = &[(8, "20"), (9, "1:38:12"), (11, "6000000000"), (24, "01"), (26, "1")];
        let t1: &[(u32, &str)] = &[(8, "2"), (9, "1:38:12"), (11, "700000000"), (24, "02"), (26, "1")];
        let text = scan_text(&[(1, "DVD disc"), (32, "DVD_VIDEO")], &[(0, t0, streams), (1, t1, streams)]);
        disc(&parse(&text)).unwrap()
    }

    /// A `/movie/{id}` record as TMDb documents it, already parsed.
    fn film_record(id: i64, title: &str, year: i32, imdb_id: Option<&str>) -> TmdbRecord {
        TmdbRecord {
            identity: TmdbIdentity { kind: TmdbKind::Movie, id },
            title: title.to_string(),
            original_title: title.to_string(),
            year: Some(year),
            original_language: Some("en".to_string()),
            runtime: Some(119),
            imdb_id: imdb_id.map(str::to_string),
            tvdb_id: None,
            seasons: Vec::new(),
        }
    }

    /// A `/tv/{id}` record with season 3's episodes 15 and 16 merged from `/tv/{id}/season/3`.
    fn office_record() -> TmdbRecord {
        TmdbRecord {
            identity: OFFICE,
            title: "The Office".to_string(),
            original_title: "The Office".to_string(),
            year: Some(2005),
            original_language: Some("en".to_string()),
            runtime: None,
            imdb_id: Some("tt0002316".to_string()),
            tvdb_id: Some(102316),
            seasons: vec![TmdbSeason {
                season_number: 3,
                episode_count: Some(25),
                episodes: vec![
                    TmdbEpisode { episode_number: 15, name: Some("Example Fifteen".to_string()), runtime: Some(22) },
                    TmdbEpisode { episode_number: 16, name: Some("Example Sixteen".to_string()), runtime: Some(22) },
                ],
            }],
        }
    }

    /// A planned feature as the planner flags a theatrical or main cut: theatrical without an edition, or when the
    /// edition names the theatrical cut.
    fn feature_role(edition: Option<&str>) -> PlannedRole {
        PlannedRole::Feature { edition: edition.map(str::to_string), theatrical: edition.is_none() || is_theatrical(edition) }
    }

    /// A planned feature the planner did not flag theatrical and left without an edition: an unnamed cut (8.3 rule 2's
    /// Other suffix) or a structural rival.
    fn unnamed_role() -> PlannedRole {
        PlannedRole::Feature { edition: None, theatrical: false }
    }

    /// The owner's Resolve collision answering `path` with `action`.
    fn answered(path: &str, action: Collision) -> Overrides {
        let collision = vec![CollisionAnswer { path: path.to_string(), action, file: None }];
        Overrides { collision, ..Overrides::default() }
    }

    /// Title 0's plain final path under `settings()` with the film's record.
    const FILM_PATH: &str = r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv";

    fn episode_role(season: Option<u32>, episodes: &[u32], name: Option<&str>) -> PlannedRole {
        PlannedRole::Episode(Episode { season, episodes: episodes.to_vec(), name: name.map(str::to_string) })
    }

    /// A plan as 6.1 step 5 leaves it: TheDiscDB knew the disc (identity 0.95, title 0.98, Direct), an English work,
    /// the given titles in the given order with their keys (spec 5), no review reason and no note.
    fn plan_of(disc: &Disc, kind: Kind, tmdb: Option<TmdbIdentity>, roles: &[(u32, PlannedRole)]) -> Plan {
        let titles = roles
            .iter()
            .enumerate()
            .map(|(order, (number, role))| {
                let title = disc.title(*number).unwrap();
                PlannedTitle {
                    key: title_key(order, title, disc.is_dvd),
                    title: *number,
                    role: role.clone(),
                    seconds: title.seconds,
                    size: title.size,
                    source_file: title.source_file.clone(),
                    suggested: false,
                    remembered: false,
                }
            })
            .collect();
        Plan {
            identity: Identity {
                step: IdentityStep::DiscdbOne,
                confidence: 0.95,
                tmdb,
                title: None,
                year: None,
                original_language: Some("en".to_string()),
                review: None,
                plausible: Vec::new(),
                runtime_check: None,
                lookup_pending: false,
                evidence: Vec::new(),
            },
            kind,
            kind_source: KindSource::Discdb,
            titles,
            mode: Mode::Direct,
            identity_confidence: 0.95,
            title_confidence: 0.98,
            reviews: Vec::new(),
            notes: Vec::new(),
            versions_left_out: Vec::new(),
            disc_number: None,
            wanted: wanted_languages(Some("en")),
            session: None,
            evidence: PlanEvidence {
                name: None,
                candidates: roles.iter().map(|(number, _)| *number).collect(),
                groups: Vec::new(),
                rivals: Vec::new(),
                title_rule: match kind {
                    Kind::Movie => Some(TitleRule::Database),
                    Kind::Tv => None,
                },
                labels: Vec::new(),
                discdb_matches: Vec::new(),
                runtime: RuntimeFacts::default(),
                sentences: Vec::new(),
                kind_lookup_pending: false,
                kind_match_fit: false,
            },
        }
    }

    /// Spec 14's defaults with both library roots set.
    fn settings() -> Settings {
        Settings { movies_root: Some(MOVIES.to_string()), tv_root: Some(SHOWS.to_string()), ..Settings::default() }
    }

    /// The inputs of the planned title `number`: no measured facts, no rip review, no read error, no override.
    fn inputs<'a>(
        plan: &'a Plan,
        disc: &'a Disc,
        number: u32,
        record: Option<&'a TmdbRecord>,
        library: &'a LibraryFacts,
        settings: &'a Settings,
    ) -> DecisionInputs<'a> {
        DecisionInputs {
            plan,
            disc,
            planned: plan.titles.iter().find(|planned| planned.title == number).unwrap(),
            title: disc.title(number).unwrap(),
            audio: AudioFacts::default(),
            subtitles: SubtitleFacts::default(),
            record,
            library,
            rip_reviews: Vec::new(),
            read_errors: Vec::new(),
            overrides: None,
            remembered_differs: false,
            missing: Vec::new(),
            folder: None,
            settings,
        }
    }

    fn path_of(decision: &FileDecision) -> &str {
        decision.path.as_ref().expect("the decision has a final path").path.as_str()
    }

    #[test]
    fn a_movie_title_gets_its_tracks_layout_path_and_confidences_and_files_automatically() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.title_key, "t00-00800");
        assert_eq!(decision.audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), vec![1]);
        assert_eq!(decision.audio.confidence, 0.95);
        assert_eq!(
            decision.subtitles.kept.iter().map(|track| (track.stream, track.role)).collect::<Vec<_>>(),
            vec![(2, SubtitleRole::Regular)]
        );
        assert_eq!(decision.subtitles.confidence, 0.90);
        // 8.10: the video track is default, then the default English audio; the default audio is English and no forced
        // track is kept, so no subtitle track is default (`default_subtitle` gives None); chapters are kept.
        assert_eq!(
            decision.layout.tracks.iter().map(|track| (track.stream, track.kind, track.default)).collect::<Vec<_>>(),
            vec![(0, StreamKind::Video, true), (1, StreamKind::Audio, true), (2, StreamKind::Subtitles, false)]
        );
        assert!(decision.layout.chapters_kept);
        assert_eq!(decision.resolution.as_deref(), Some("2160p"));
        assert_eq!(decision.edition, None);
        assert_eq!(
            decision.path,
            Some(NamedPath {
                root: MOVIES.to_string(),
                components: vec![
                    "Film (2010) {tmdb-12345}".to_string(),
                    "Film (2010) {tmdb-12345} - 2160p.mkv".to_string(),
                ],
                path: r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv".to_string(),
            })
        );
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 0.98, track: 0.90 });
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert!(decision.notes.is_empty(), "{:?}", decision.notes);
        assert!(decision.read_errors.is_empty());
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    /// KP4-R7: a pass that was due and has no result is asked about, and its note says what nobody knows.
    #[test]
    fn a_missing_pass_is_a_question_and_a_note() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let without = |pass: Pass| MissingPass { pass, streams: vec![1, 2], for_menu: false, both_named: false };
        let decided_without = |missing: Vec<MissingPass>| {
            decide(&DecisionInputs { missing, ..inputs(&plan, &disc, 0, Some(&record), &library, &settings) }).unwrap()
        };
        let decided = |missing: &[Pass]| decided_without(missing.iter().map(|pass| without(*pass)).collect());
        let nothing_missing = decided(&[]);
        assert_eq!(nothing_missing.disposition, Disposition::AutoFile);
        assert_eq!(serde_json::to_value(&nothing_missing).unwrap().get("missing"), None);
        let levels = "the sound levels were not measured for these tracks, so a commentary could pass for the movie's \
                      sound";
        let checksums = "the sound tracks were not compared, so one of them could be there twice";
        let subtitles = "the subtitles were not timed and read, so only their number of lines says what they are";
        let cases = [
            (Pass::Levels, ReviewReason::AudioReferenceUnclear, levels),
            (Pass::Checksums, ReviewReason::AudioReferenceUnclear, checksums),
            (Pass::Subtitles, ReviewReason::SubtitleAmbiguous, subtitles),
        ];
        let note = |detail: &str| Noted { note: Note::PassMissing, stream: None, detail: detail.to_string() };
        for (pass, reason, detail) in cases {
            let decision = decided(&[pass]);
            assert_eq!(decision.reviews, [reason], "{pass:?}");
            assert_eq!(decision.notes, [note(detail)], "{pass:?}");
            assert_eq!(decision.missing, [without(pass)], "{pass:?}");
            assert_eq!(decision.disposition, Disposition::NeedsReview, "{pass:?}");
            assert_eq!((&decision.audio, &decision.subtitles), (&nothing_missing.audio, &nothing_missing.subtitles));
            assert_eq!((&decision.layout, &decision.path), (&nothing_missing.layout, &nothing_missing.path));
        }
        let all = decided(&cases.map(|(pass, _, _)| pass));
        assert_eq!(all.reviews, [ReviewReason::AudioReferenceUnclear, ReviewReason::SubtitleAmbiguous]);
        assert_eq!(all.notes, cases.map(|(_, _, detail)| note(detail)));
        // KP4-E21: checksums that only the menu's word on one of two tracks asks for say so, in the document too.
        let for_menu = MissingPass { for_menu: true, ..without(Pass::Checksums) };
        let decision = decided_without(vec![for_menu.clone()]);
        let detail = "two sound tracks look the same and the disc's menu names one of them, but they were not \
                      compared, so its word could be about both";
        assert_eq!(decision.reviews, [ReviewReason::AudioReferenceUnclear]);
        assert_eq!(decision.notes, [note(detail)]);
        let written = |missing: &MissingPass| serde_json::to_value(missing).unwrap();
        assert_eq!(written(&decision.missing[0]), json!({"pass": "checksums", "streams": [1, 2], "for_menu": true}));
        assert_eq!(written(&without(Pass::Checksums)), json!({"pass": "checksums", "streams": [1, 2]}));
        // The menu can also name both, each as something else (KP4-E24).
        let both = MissingPass { both_named: true, ..for_menu };
        let decision = decided_without(vec![both]);
        let detail = "two sound tracks look the same and the disc's menu names them differently, but they were not \
                      compared, so each word could be about both";
        assert_eq!(decision.notes, [note(detail)]);
        let as_json = json!({"pass": "checksums", "streams": [1, 2], "for_menu": true, "both_named": true});
        assert_eq!(written(&decision.missing[0]), as_json);
        // KP4-R9: a menu map that is not made holds no job.
        assert_eq!(decided(&[Pass::MenuMap]), nothing_missing);
    }

    /// The answers are those of the settings, and an open question stops the decision (KP3-R1).
    #[test]
    fn a_decision_follows_the_answers_of_its_settings() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let subtitles = |keep: Option<Keep>| {
            let settings = Settings { keep, ..settings() };
            let decided = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings));
            decided.map(|decision| decision.subtitles.kept.len())
        };
        assert_eq!(subtitles(None), Ok(1));
        assert_eq!(subtitles(Some(todays_answers())), Ok(1));
        let none = Keep { subtitle_languages: Some(SubtitleLanguages::None), ..todays_answers() };
        assert_eq!(subtitles(Some(none)), Ok(0));
        let open = subtitles(Some(Keep { cuts: None, ..todays_answers() })).unwrap_err();
        assert!(open.starts_with("not every question on what to keep is answered: cuts."), "{open}");
    }

    #[test]
    fn a_second_cut_is_filed_under_its_edition_name_in_the_combined_style() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[(0, feature_role(Some("Theatrical Cut"))), (1, feature_role(Some("Unrated Cut")))],
        );
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = Settings { edition_style: EditionStyle::Combined, ..settings() };
        let theatrical = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        let unrated = decide(&inputs(&plan, &disc, 1, Some(&record), &library, &settings)).unwrap();
        assert_eq!(theatrical.edition.as_deref(), Some("Theatrical Cut"));
        assert_eq!(
            path_of(&theatrical),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p Theatrical Cut {edition-Theatrical Cut}.mkv"
        );
        assert_eq!(unrated.title_key, "t01-00801");
        assert_eq!(unrated.edition.as_deref(), Some("Unrated Cut"));
        assert_eq!(
            path_of(&unrated),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p Unrated Cut {edition-Unrated Cut}.mkv"
        );
    }

    #[test]
    fn the_plex_edition_style_files_a_cut_in_a_folder_of_its_own() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[(0, feature_role(Some("Theatrical Cut"))), (1, feature_role(Some("Unrated Cut")))],
        );
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = Settings { edition_style: EditionStyle::Plex, ..settings() };
        let unrated = decide(&inputs(&plan, &disc, 1, Some(&record), &library, &settings)).unwrap();
        assert_eq!(
            path_of(&unrated),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345} {edition-Unrated Cut}\Film (2010) {tmdb-12345} {edition-Unrated Cut} - 2160p.mkv"
        );
    }

    #[test]
    fn a_lone_theatrical_cut_is_named_when_the_library_folder_already_holds_an_edition_named_file() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts { folder_has_edition_named_file: true, ..LibraryFacts::default() };
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.edition.as_deref(), Some("Theatrical Cut"));
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p Theatrical Cut.mkv"
        );
    }

    #[test]
    fn two_structural_rivals_get_no_edition_name_until_the_owner_names_them() {
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        plan.evidence.title_rule = Some(TitleRule::Structure);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.edition, None);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv"
        );
    }

    #[test]
    fn an_unnamed_cut_keeps_no_edition_name_beside_the_theatrical_cut() {
        // Task 7's plan of two labelled cuts, FPL_MainFeature and FPL_MainFeature_DC (8.3 rule 2): the first is the
        // "Theatrical Cut", the second an unnamed cut (edition None, not theatrical) held with `unnamed_cut`.
        let disc = film_disc();
        let mut plan =
            plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(Some("Theatrical Cut"))), (1, unnamed_role())]);
        plan.evidence.title_rule = Some(TitleRule::Labels);
        plan.title_confidence = 0.60;
        plan.mode = Mode::Copy;
        plan.reviews = vec![ReviewReason::UnnamedCut];
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let theatrical = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        let unnamed = decide(&inputs(&plan, &disc, 1, Some(&record), &library, &settings)).unwrap();
        assert_eq!(theatrical.edition.as_deref(), Some("Theatrical Cut"));
        // Not a second "Theatrical Cut": the owner names it in review (8.4), and the two files never share a path.
        assert_eq!(unnamed.edition, None);
        assert_eq!(
            path_of(&unnamed),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv"
        );
        assert_ne!(path_of(&unnamed), path_of(&theatrical));
        assert_eq!(unnamed.reviews, vec![ReviewReason::UnnamedCut]);
        assert_eq!(unnamed.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn an_edition_name_is_cut_to_32_characters() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[
                (0, feature_role(Some("Theatrical Cut"))),
                (1, feature_role(Some("The Extended Director's Cut With Extra Scenes"))),
            ],
        );
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 1, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.edition.as_deref(), Some("The Extended Director's Cut With"));
    }

    #[test]
    fn the_owners_cut_name_replaces_the_planned_edition_and_sets_the_title_confidence_to_100() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[(0, feature_role(Some("Theatrical Cut"))), (1, feature_role(Some("Unrated Cut")))],
        );
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            titles: vec![TitleOverrideEntry { title: 1, role: TitleRole::Cut { edition: "Director's Cut".to_string() } }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 1, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.edition.as_deref(), Some("Director's Cut"));
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p Director's Cut.mkv"
        );
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 1.00, track: 0.90 });
    }

    #[test]
    fn jellyfin10_compat_adds_the_tmdbid_tag_to_the_folder_and_the_file() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = Settings { jellyfin10_compat: true, ..settings() };
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345} [tmdbid-12345]\Film (2010) {tmdb-12345} [tmdbid-12345] - 2160p.mkv"
        );
        assert!(decision.notes.is_empty(), "{:?}", decision.notes);
    }

    #[test]
    fn a_year_like_tmdb_id_without_an_imdb_id_leaves_the_compat_tag_out_with_its_note_and_still_files() {
        let disc = film_disc();
        let year_like = TmdbIdentity { kind: TmdbKind::Movie, id: 1999 };
        let plan = plan_of(&disc, Kind::Movie, Some(year_like), &[(0, feature_role(None))]);
        let record = film_record(1999, "Film", 2010, None);
        let library = LibraryFacts::default();
        let settings = Settings { jellyfin10_compat: true, ..settings() };
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-1999}\Film (2010) {tmdb-1999} - 2160p.mkv"
        );
        assert!(decision.notes.iter().any(|noted| noted.note == Note::CompatTagOmitted), "{:?}", decision.notes);
        assert!(decision.reviews.is_empty());
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn without_a_movies_root_no_path_is_built_and_the_job_is_held_without_a_review_reason() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = Settings::default();
        assert_eq!(settings.movies_root, None);
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.resolution.as_deref(), Some("2160p"));
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 0.98, track: 0.90 });
        assert!(decision.reviews.is_empty());
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn without_a_tmdb_record_no_path_is_built_and_the_job_is_held() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, None, &library, &settings)).unwrap();
        assert_eq!(decision.path, None);
        assert!(decision.reviews.is_empty());
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn a_feature_without_a_video_height_builds_no_path_and_is_held_without_a_review_reason() {
        // 8.9's resolution label comes from the first video stream's attribute 19: without it a feature has no label to
        // name its file by, so it has no path and is held (Open point 38) with no review reason of its own.
        let mut disc = film_disc();
        disc.titles.get_mut(&0).unwrap().streams[0].video_size = None;
        assert_eq!(disc.title(0).unwrap().video_height(), None);
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.resolution, None);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::NeedsReview);

        // An episode's file name has no resolution label, so the same missing height leaves its path built.
        let mut office = office_disc();
        office.titles.get_mut(&0).unwrap().streams[0].video_size = None;
        let plan = plan_of(&office, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[15], Some("Example Fifteen")))]);
        let record = office_record();
        let decision = decide(&inputs(&plan, &office, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.resolution, None);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E15 - Example Fifteen.mkv"
        );
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn a_tmdb_record_given_without_an_identity_is_ignored() {
        // The plan has no TMDb identity and the owner set none: the record names no file (8.9 takes title and year from
        // the identity's own record) and brings no original language, so the plan's English-only wanted set stands.
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, None, &[(2, feature_role(None))]);
        let mut record = film_record(12345, "Film", 2010, Some("tt0012345"));
        record.original_language = Some("es".to_string());
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 2, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert!(decision.audio.dropped.contains(&(2, AudioDrop::UnwantedLanguage)), "{:?}", decision.audio.dropped);
    }

    #[test]
    fn a_tmdb_record_of_another_identity_is_refused() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(54321, "Other Film", 2011, Some("tt0054321"));
        let library = LibraryFacts::default();
        let settings = settings();
        assert_eq!(
            decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)),
            Err("the TMDb record is movie 54321 but the job's identity is movie 12345: title and year come from the \
                 identity's own record (spec 8.9)"
                .to_string())
        );
    }

    #[test]
    fn the_owners_set_identity_names_the_file_and_sets_the_identity_confidence_to_100() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(54321, "Other Film", 2011, Some("tt0054321"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides =
            Overrides { identity: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 54321 }), ..Overrides::default() };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Other Film (2011) {tmdb-54321}\Other Film (2011) {tmdb-54321} - 2160p.mkv"
        );
        assert_eq!(decision.confidences, Confidences { identity: 1.00, title: 0.98, track: 0.90 });
    }

    #[test]
    fn a_file_already_at_the_final_path_raises_path_collision() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.reviews, vec![ReviewReason::PathCollision]);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv"
        );
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn keep_both_files_the_new_copy_under_the_distinguishing_label_2() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let settings = settings();
        let overrides = answered(FILM_PATH, Collision::KeepBoth);
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p 2.mkv"
        );
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
        let gone = LibraryFacts::default();
        let mut input = inputs(&plan, &disc, 0, Some(&record), &gone, &settings);
        input.overrides = Some(&overrides);
        let plain = decide(&input).unwrap();
        assert_eq!(
            path_of(&plain),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv"
        );
        assert!(plain.reviews.is_empty(), "{:?}", plain.reviews);
        assert_eq!((decision.copy, plain.copy), (Some(2), None));
    }

    #[test]
    fn keep_both_takes_the_next_free_copy_label() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let settings = settings();
        let overrides = answered(FILM_PATH, Collision::KeepBoth);
        let taken = LibraryFacts { path_collision: true, copy_labels_taken: 1, ..LibraryFacts::default() };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &taken, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p 3.mkv"
        );
        assert!(!decision.reviews.contains(&ReviewReason::PathCollision), "{:?}", decision.reviews);
        assert_eq!(decision.copy, Some(3));
        let none = LibraryFacts { path_collision: true, copy_labels_taken: 0, ..LibraryFacts::default() };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &none, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p 2.mkv"
        );
        assert_eq!(decision.copy, Some(2));
    }

    #[test]
    fn copy_labels_taken_without_a_keep_both_answer_changes_nothing() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let settings = settings();
        let counted = LibraryFacts { path_collision: true, copy_labels_taken: 3, ..LibraryFacts::default() };
        let uncounted = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let replace = answered(FILM_PATH, Collision::Replace);
        for overrides in [None, Some(&replace)] {
            let mut with = inputs(&plan, &disc, 0, Some(&record), &counted, &settings);
            with.overrides = overrides;
            let mut without = inputs(&plan, &disc, 0, Some(&record), &uncounted, &settings);
            without.overrides = overrides;
            assert_eq!(decide(&with), decide(&without), "{overrides:?}");
        }
    }

    #[test]
    fn library_facts_without_taken_copies_serialise_as_before() {
        let collided = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        for facts in [LibraryFacts::default(), collided.clone()] {
            let value = serde_json::to_value(&facts).unwrap();
            assert!(value.get("copy_labels_taken").is_none(), "{value}");
        }
        let read: LibraryFacts = serde_json::from_value(serde_json::json!({
            "folder_has_edition_named_file": false,
            "earlier_edition_names": {},
            "path_collision": true
        }))
        .unwrap();
        assert_eq!(read, collided);
        let two = LibraryFacts { copy_labels_taken: 2, ..collided };
        let value = serde_json::to_value(&two).unwrap();
        assert_eq!(value["copy_labels_taken"], serde_json::json!(2));
        assert_eq!(serde_json::from_value::<LibraryFacts>(value).unwrap(), two);
    }

    #[test]
    fn replace_files_at_the_same_path_without_path_collision() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let settings = settings();
        let overrides = answered(FILM_PATH, Collision::Replace);
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv"
        );
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
        assert_eq!(decision.copy, None);
    }

    #[test]
    fn a_decision_without_a_copy_label_writes_no_copy_key() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let settings = settings();
        let library = LibraryFacts::default();
        let plain = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(plain.copy, None);
        let value = serde_json::to_value(&plain).unwrap();
        assert!(value.get("copy").is_none(), "{value}");
        assert_eq!(serde_json::from_value::<FileDecision>(value).unwrap(), plain);
        let collided = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let overrides = answered(FILM_PATH, Collision::KeepBoth);
        let mut input = inputs(&plan, &disc, 0, Some(&record), &collided, &settings);
        input.overrides = Some(&overrides);
        let labelled = decide(&input).unwrap();
        let value = serde_json::to_value(&labelled).unwrap();
        assert_eq!(value["copy"], serde_json::json!(2));
        assert_eq!(serde_json::from_value::<FileDecision>(value).unwrap(), labelled);
    }

    #[test]
    fn a_discarded_job_is_never_decided() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let settings = settings();
        let overrides = answered(FILM_PATH, Collision::Discard);
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        assert_eq!(
            decide(&input),
            Err("the owner discarded the job (spec 11 Resolve collision), so title 0 (t00-00800) is not decided".to_string())
        );
    }

    // ---- the folder that is already in the library (LF-R6, LF-R9) ----

    /// What a look at the library gave for `identity`: one folder found, the folder in use, and whether the question
    /// is still open.
    fn looked_up(identity: TmdbIdentity, using: Option<&str>, open: bool) -> WorkFolder {
        WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity,
            using: using.map(str::to_string),
            how: using.map(|_| FolderHow::Answer),
            found: vec![FoundFolder { name: "Old Name (2010)".to_string(), used_for: None }],
            gone: None,
            open,
            seasons: BTreeMap::new(),
        }
    }

    #[test]
    fn a_film_is_filed_in_the_folder_in_use() {
        let disc = film_disc();
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let folder = looked_up(FILM, Some("Old Name (2010)"), false);
        for (edition, file) in
            [(None, "Old Name (2010) - 2160p.mkv"), (Some("Unrated Cut"), "Old Name (2010) - 2160p Unrated Cut.mkv")]
        {
            let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(edition))]);
            let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
            input.folder = Some(&folder);
            let decision = decide(&input).unwrap();
            let path = decision.path.unwrap();
            assert_eq!(path.root, MOVIES);
            assert_eq!(path.components, ["Old Name (2010)", file]);
            assert_eq!((decision.reviews, decision.disposition), (Vec::new(), Disposition::AutoFile));
        }
    }

    /// The collision and its answer are about the path in the folder in use.
    #[test]
    fn keep_both_in_the_folder_in_use_takes_the_copy_label_there() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let settings = settings();
        let folder = looked_up(FILM, Some("Old Name (2010)"), false);
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.folder = Some(&folder);
        let shown = decide(&input).unwrap();
        assert_eq!(shown.reviews, vec![ReviewReason::PathCollision]);
        let answers = answered(path_of(&shown), Collision::KeepBoth);
        input.overrides = Some(&answers);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.path.unwrap().components, ["Old Name (2010)", "Old Name (2010) - 2160p 2.mkv"]);
        assert_eq!(decision.reviews, vec![]);
        let of_the_own_path = answered(FILM_PATH, Collision::KeepBoth);
        input.overrides = Some(&of_the_own_path);
        assert_eq!(decide(&input).unwrap().reviews, vec![ReviewReason::PathCollision]);
    }

    #[test]
    fn an_episode_is_filed_in_the_shows_folder_and_its_season_folder() {
        let disc = office_disc();
        let roles = [(0, episode_role(Some(3), &[15], None)), (1, episode_role(Some(4), &[1], None))];
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &roles);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let seasons = BTreeMap::from([(3, "Season 3".to_string())]);
        let folder = WorkFolder { seasons, ..looked_up(OFFICE, Some("Old Show"), false) };
        for (number, season_folder) in [(0, "Season 3"), (1, "Season 04")] {
            let mut input = inputs(&plan, &disc, number, Some(&record), &library, &settings);
            let own = decide(&input).unwrap().path.unwrap().components;
            input.folder = Some(&folder);
            let path = decide(&input).unwrap().path.unwrap();
            assert_eq!(path.components, ["Old Show", season_folder, own[2].as_str()]);
        }
    }

    /// LF-R6: until the question is answered the path is the namer's own, whatever folder stood before.
    #[test]
    fn an_open_folder_question_holds_the_title_under_the_namers_own_path() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        for using in [None, Some("Old Name (2010)")] {
            let folder = looked_up(FILM, using, true);
            let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
            input.folder = Some(&folder);
            let decision = decide(&input).unwrap();
            assert_eq!(path_of(&decision), FILM_PATH, "{using:?}");
            assert_eq!(decision.reviews, vec![ReviewReason::FolderFound], "{using:?}");
            assert_eq!(decision.disposition, Disposition::NeedsReview, "{using:?}");
        }
        // An episode: neither the show's folder in use nor its season folder is taken.
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[15], None))]);
        let record = office_record();
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        let own = decide(&input).unwrap();
        assert_eq!(own.path.as_ref().unwrap().components[1], "Season 03");
        assert_eq!(own.reviews, vec![]);
        let seasons = BTreeMap::from([(3, "Season 3".to_string())]);
        let folder = WorkFolder { seasons, ..looked_up(OFFICE, Some("Old Show"), true) };
        input.folder = Some(&folder);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.path, own.path);
        assert_eq!(decision.reviews, vec![ReviewReason::FolderFound]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn a_folder_looked_up_for_another_work_is_ignored() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decided = |folder: Option<&WorkFolder>| {
            let input = DecisionInputs { folder, ..inputs(&plan, &disc, 0, Some(&record), &library, &settings) };
            decide(&input).unwrap()
        };
        let show_of_that_number = TmdbIdentity { kind: TmdbKind::Tv, ..FILM };
        for other in [TmdbIdentity { id: 54321, ..FILM }, show_of_that_number] {
            for open in [false, true] {
                let folder = looked_up(other, Some("Old Name (2010)"), open);
                assert_eq!(decided(Some(&folder)), decided(None), "{other:?} {open}");
            }
        }
    }

    #[test]
    fn a_title_without_a_path_gets_no_folder_found() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let folder = looked_up(FILM, None, true);
        let no_root = Settings { movies_root: None, ..settings() };
        for (record, settings) in [(None, settings()), (Some(&record), no_root)] {
            let mut input = inputs(&plan, &disc, 0, record, &library, &settings);
            input.folder = Some(&folder);
            let decision = decide(&input).unwrap();
            assert_eq!((decision.path, decision.reviews), (None, Vec::new()));
        }
    }

    /// A job without a folder, and one whose answer is a new folder, are decided as before there was a look.
    #[test]
    fn without_a_folder_no_byte_of_a_decision_changes() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        let without = serde_json::to_string(&decide(&input).unwrap()).unwrap();
        assert!(!without.contains("\"folder"), "{without}");
        let new = looked_up(FILM, None, false);
        input.folder = Some(&new);
        assert_eq!(serde_json::to_string(&decide(&input).unwrap()).unwrap(), without);
    }

    #[test]
    fn a_blank_library_root_builds_no_path_and_holds_the_job() {
        // F14: a settings file with "movies_root": "" (or blanks, or separators only) is a root not set: no relative path
        // is built, and the decision needs review, as with no root at all; the same for tv_root.
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        for blank in ["", "  ", "/", r"\\"] {
            let settings = Settings { movies_root: Some(blank.to_string()), ..settings() };
            let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
            assert_eq!(decision.path, None, "{blank:?}");
            assert_eq!(decision.disposition, Disposition::NeedsReview, "{blank:?}");
        }
        let office = office_disc();
        let episodes = plan_of(&office, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[15], Some("Example Fifteen")))]);
        let shows = office_record();
        let settings = Settings { tv_root: Some(String::new()), ..settings() };
        let decision = decide(&inputs(&episodes, &office, 0, Some(&shows), &library, &settings)).unwrap();
        assert_eq!((decision.path, decision.disposition), (None, Disposition::NeedsReview));
    }

    #[test]
    fn a_resolved_collision_covers_only_the_final_path_the_owner_answered() {
        // F5: in one review the owner sets the identity to another film (54321) and answers Replace for the collision
        // shown, the plain path of the planned identity. The decision made again builds the other film's path, where the
        // library holds another file: that collision was never answered, so path_collision holds the job again.
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let other = film_record(54321, "Other Film", 2011, Some("tt0054321"));
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let settings = settings();
        for action in [Collision::Replace, Collision::KeepBoth] {
            let overrides = Overrides {
                identity: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 54321 }),
                ..answered(FILM_PATH, action)
            };
            let mut input = inputs(&plan, &disc, 0, Some(&other), &library, &settings);
            input.overrides = Some(&overrides);
            let decision = decide(&input).unwrap();
            assert_eq!(
                path_of(&decision),
                r"\\nas\media\Movies\Other Film (2011) {tmdb-54321}\Other Film (2011) {tmdb-54321} - 2160p.mkv",
                "{action:?}"
            );
            assert_eq!(decision.reviews, vec![ReviewReason::PathCollision], "{action:?}");
            assert_eq!(decision.disposition, Disposition::NeedsReview, "{action:?}");
        }
        // The answer matches its path whatever the case or the separators (spec 7's Windows shares).
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let overrides = answered(&FILM_PATH.to_lowercase().replace('\\', "/"), Collision::Replace);
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
    }

    #[test]
    fn a_record_fetched_after_planning_gives_the_wanted_languages_its_original_language() {
        // F2: the plan was made with TMDb pending, so its identity (TheDiscDB's 12345) has no original language and its
        // wanted languages are English only. The record fetched before the file phase is the same identity's and says the
        // film is Spanish: the Spanish track is wanted (R4, 8.6 "Languages"), not dropped as an unwanted language.
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(2, feature_role(None))]);
        plan.identity.original_language = None;
        plan.wanted = wanted_languages(None);
        let mut record = film_record(12345, "Film", 2010, Some("tt0012345"));
        record.original_language = Some("es".to_string());
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 2, Some(&record), &library, &settings)).unwrap();
        let mut kept: Vec<u32> = decision.audio.kept.iter().map(|track| track.stream).collect();
        kept.sort_unstable();
        assert_eq!(kept, vec![1, 2]);
        assert!(!decision.audio.dropped.contains(&(2, AudioDrop::UnwantedLanguage)), "{:?}", decision.audio.dropped);
        // Without the record the plan's English-only set stands.
        let unnamed = decide(&inputs(&plan, &disc, 2, None, &library, &settings)).unwrap();
        assert!(unnamed.audio.dropped.contains(&(2, AudioDrop::UnwantedLanguage)), "{:?}", unnamed.audio.dropped);
    }

    #[test]
    fn a_lone_unnamed_cut_keeps_no_edition_and_cannot_be_remembered_until_the_owner_names_it() {
        // F11: the plan's only feature is an unnamed cut (8.3 rule 2's FPL_MainFeature_IMAX: an Other suffix, edition None,
        // not theatrical, 0.60 with unnamed_cut). The film's library folder already holds an edition-named file, which
        // names a theatrical cut "Theatrical Cut" (8.4); the unnamed cut keeps no edition, and Remember refuses it.
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role())]);
        plan.title_confidence = 0.60;
        plan.reviews = vec![ReviewReason::UnnamedCut];
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts { folder_has_edition_named_file: true, ..LibraryFacts::default() };
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.edition, None);
        assert_eq!(path_of(&decision), FILM_PATH);
        assert_eq!(
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &Made::default()),
            Err("planned title 0 (t00-00800) is a cut without an edition name to remember: name it first (spec 8.4)"
                .to_string())
        );
        // The theatrical cut alone, beside the same edition-named file, is named "Theatrical Cut" and remembered.
        let theatrical = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let decision = decide(&inputs(&theatrical, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.edition.as_deref(), Some("Theatrical Cut"));
        let remembered =
            remember(FINGERPRINT, &disc, &theatrical, &[decision], &Overrides::default(), &Made::default()).unwrap();
        assert_eq!(remembered.titles[0].role, TitleRole::Feature);
    }

    #[test]
    fn read_errors_are_carried_with_their_offsets_and_raise_read_errors() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let errors = vec![ReadError { offset: "1048576".to_string(), count: 3, message: SCRAMBLED.to_string() }];
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.rip_reviews = vec![ReviewReason::ReadErrors];
        input.read_errors = errors.clone();
        let decision = decide(&input).unwrap();
        assert_eq!(decision.reviews, vec![ReviewReason::ReadErrors]);
        assert_eq!(decision.read_errors, errors);
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 0.98, track: 0.90 });
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn read_errors_is_raised_exactly_when_the_rip_logged_read_errors() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let mut carried_without_errors = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        carried_without_errors.rip_reviews = vec![ReviewReason::ReadErrors];
        let decision = decide(&carried_without_errors).unwrap();
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
        let mut errors_without_the_reason = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        errors_without_the_reason.read_errors =
            vec![ReadError { offset: "1048576".to_string(), count: 1, message: SCRAMBLED.to_string() }];
        assert_eq!(decide(&errors_without_the_reason).unwrap().reviews, vec![ReviewReason::ReadErrors]);
    }

    #[test]
    fn verify_failed_and_copy_hash_errors_from_the_rip_hold_the_job_and_lower_no_confidence() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.rip_reviews = vec![ReviewReason::VerifyFailed, ReviewReason::CopyHashErrors];
        let decision = decide(&input).unwrap();
        assert_eq!(decision.reviews, vec![ReviewReason::CopyHashErrors, ReviewReason::VerifyFailed]);
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 0.98, track: 0.90 });
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn the_plans_review_reasons_and_notes_are_carried_into_the_decision() {
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        plan.reviews = vec![ReviewReason::IdentityAmbiguous];
        plan.notes = vec![Noted {
            note: Note::LabelRuleUnavailable,
            stream: None,
            detail: "MakeMKV did not report a Java runtime in use".to_string(),
        }];
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.reviews, vec![ReviewReason::IdentityAmbiguous]);
        assert_eq!(decision.notes, plan.notes);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn the_owners_assign_titles_answers_the_plans_title_review_reasons() {
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        plan.reviews = vec![ReviewReason::TitleAmbiguous, ReviewReason::MultipleFeatures, ReviewReason::UnnamedCut];
        plan.title_confidence = 0.60;
        plan.mode = Mode::Copy;
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides =
            Overrides { titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Feature }], ..Overrides::default() };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 1.00, track: 0.90 });
        assert_eq!(decision.disposition, Disposition::AutoFile);
        let mut also_identity = plan.clone();
        also_identity.reviews.push(ReviewReason::IdentityAmbiguous);
        let mut input = inputs(&also_identity, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        assert_eq!(decide(&input).unwrap().reviews, vec![ReviewReason::IdentityAmbiguous]);
    }

    #[test]
    fn the_owners_set_identity_answers_the_plans_identity_review_reasons() {
        let disc = film_disc();
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides { identity: Some(FILM), ..Overrides::default() };
        let mut ambiguous = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        ambiguous.reviews = vec![ReviewReason::IdentityAmbiguous];
        ambiguous.identity_confidence = 0.50;
        let mut unknown = plan_of(&disc, Kind::Movie, None, &[(0, feature_role(None))]);
        unknown.reviews = vec![ReviewReason::IdentityUnknown];
        unknown.identity_confidence = 0.0;
        for plan in [&ambiguous, &unknown] {
            let mut input = inputs(plan, &disc, 0, Some(&record), &library, &settings);
            input.overrides = Some(&overrides);
            let decision = decide(&input).unwrap();
            assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
            assert_eq!(decision.confidences, Confidences { identity: 1.00, title: 0.98, track: 0.90 });
            assert_eq!(
                path_of(&decision),
                r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv"
            );
            assert_eq!(decision.disposition, Disposition::AutoFile);
        }
    }

    #[test]
    fn no_wanted_audio_from_the_audio_rule_holds_the_job() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(3, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 3, Some(&record), &library, &settings)).unwrap();
        assert!(decision.audio.kept.is_empty());
        assert_eq!(decision.reviews, vec![ReviewReason::NoWantedAudio]);
        assert_eq!(decision.resolution.as_deref(), Some("1080p"));
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    /// Ruling T32-E25: the owner's `keep` answer for a track dropped as unwanted_language keeps it, and
    /// no_wanted_audio is not raised.
    #[test]
    fn a_keep_answer_settles_no_wanted_audio() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(3, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            audio: vec![AudioTrackOverride {
                title: 3,
                stream: 1,
                action: AudioOverride::Keep { order: Some(0), default: false },
            }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 3, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), vec![1]);
        assert!(decision.audio.dropped.is_empty(), "{:?}", decision.audio.dropped);
        assert!(!decision.reviews.contains(&ReviewReason::NoWantedAudio), "{:?}", decision.reviews);
    }

    #[test]
    fn a_plan_title_confidence_of_085_files_automatically() {
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        plan.title_confidence = 0.85;
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.confidences.title, 0.85);
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn a_plan_title_confidence_of_060_holds_the_job_without_a_review_reason_of_its_own() {
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        plan.title_confidence = 0.60;
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.confidences.title, 0.60);
        assert!(decision.reviews.is_empty());
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn an_auto_threshold_of_095_holds_the_090_track_until_the_owner_overrides_every_track() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = Settings { auto_threshold: 0.95, ..settings() };
        let held = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(held.confidences.track, 0.90);
        assert_eq!(held.disposition, Disposition::NeedsReview);
        let overrides = Overrides {
            audio: vec![AudioTrackOverride {
                title: 0,
                stream: 1,
                action: AudioOverride::Keep { order: Some(0), default: true },
            }],
            subtitles: vec![SubtitleTrackOverride {
                title: 0,
                stream: 2,
                action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
            }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let approved = decide(&input).unwrap();
        assert_eq!(approved.confidences, Confidences { identity: 0.95, title: 0.98, track: 1.00 });
        assert_eq!(approved.disposition, Disposition::AutoFile);
    }

    #[test]
    fn the_owners_audio_overrides_set_audio_to_100_and_the_track_stays_at_the_subtitles_090() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            audio: vec![AudioTrackOverride {
                title: 0,
                stream: 1,
                action: AudioOverride::Keep { order: Some(0), default: true },
            }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.audio.confidence, 1.00);
        assert_eq!(decision.subtitles.confidence, 0.90);
        assert_eq!(decision.confidences.track, 0.90);
    }

    #[test]
    fn the_owners_audio_and_subtitle_overrides_together_set_the_track_confidence_to_100() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            audio: vec![AudioTrackOverride {
                title: 0,
                stream: 1,
                action: AudioOverride::Keep { order: Some(0), default: true },
            }],
            subtitles: vec![SubtitleTrackOverride {
                title: 0,
                stream: 2,
                action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
            }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.subtitles.confidence, 1.00);
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 0.98, track: 1.00 });
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn a_title_the_owner_ignored_is_refused() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides =
            Overrides { titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Ignored }], ..Overrides::default() };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        assert_eq!(
            decide(&input),
            Err("the owner's Assign titles ignores title 0 (t00-00800), so nothing is filed for it".to_string())
        );
    }

    /// The role of an extra, a trailer that TheDiscDB names.
    fn extra_role() -> PlannedRole {
        PlannedRole::Extra { kind: ExtraKind::Trailer, name: Some("Teaser".to_string()) }
    }

    #[test]
    fn an_extra_is_never_decided() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(1, feature_role(None)), (0, extra_role())]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let (library, settings) = (LibraryFacts::default(), settings());
        let named = TitleOverrideEntry { title: 0, role: TitleRole::Extra };
        let overrides = Overrides { titles: vec![named], ..Overrides::default() };
        for given in [None, Some(&overrides)] {
            let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
            input.overrides = given;
            let refused = "title 0 (t01-00800) is an extra, so nothing is decided for it";
            assert_eq!(decide(&input), Err(refused.to_string()));
        }
        // A title of the film that an answer calls an extra gets none either.
        let film = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let mut input = inputs(&film, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let refused = "the owner's Assign titles calls title 0 (t00-00800) an extra, so nothing is decided for it";
        assert_eq!(decide(&input), Err(refused.to_string()));
    }

    #[test]
    fn a_title_that_is_not_wanted_is_never_decided() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, PlannedRole::NotWanted)]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        // T34-R5: with or without the answers that made it so, such a title gets no decision.
        let ignored = TitleOverrideEntry { title: 0, role: TitleRole::Ignored };
        let overrides = Overrides { titles: vec![ignored], ..Overrides::default() };
        for given in [None, Some(&overrides)] {
            let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
            input.overrides = given;
            assert_eq!(
                decide(&input),
                Err("title 0 (t00-00800) is not wanted, so nothing is filed for it".to_string())
            );
        }
    }

    #[test]
    fn a_planned_title_that_is_not_in_the_plan_is_refused() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let stranger = PlannedTitle { key: "t05-00800".to_string(), ..plan.titles[0].clone() };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.planned = &stranger;
        assert_eq!(decide(&input), Err("the plan holds no title 0 with key t05-00800".to_string()));
    }

    #[test]
    fn a_planned_title_decided_from_another_scan_title_is_refused() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.title = disc.title(1).unwrap();
        assert_eq!(
            decide(&input),
            Err("planned title 0 (t00-00800) cannot be decided from scan title 1".to_string())
        );
    }

    #[test]
    fn a_mapped_episode_is_filed_in_its_season_folder_under_its_title() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[15], Some("Example Fifteen")))]);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.title_key, "t00-00001");
        assert_eq!(decision.resolution.as_deref(), Some("1080p"));
        assert_eq!(decision.edition, None);
        assert_eq!(
            decision.path,
            Some(NamedPath {
                root: SHOWS.to_string(),
                components: vec![
                    "The Office (2005) {tmdb-2316}".to_string(),
                    "Season 03".to_string(),
                    "The Office (2005) - S03E15 - Example Fifteen.mkv".to_string(),
                ],
                path: r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E15 - Example Fifteen.mkv"
                    .to_string(),
            })
        );
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn a_multi_episode_title_is_filed_under_its_episode_range_with_its_names_joined() {
        let disc = office_disc();
        let plan = plan_of(
            &disc,
            Kind::Tv,
            Some(OFFICE),
            &[(3, episode_role(Some(3), &[12, 13], Some("Example One/Example Two")))],
        );
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 3, Some(&record), &library, &settings)).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E12-E13 - Example One & Example Two.mkv"
        );
    }

    #[test]
    fn an_episode_without_a_name_of_its_own_takes_tmdbs_episode_name() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(1, episode_role(Some(3), &[16], None))]);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 1, Some(&record), &library, &settings)).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E16 - Example Sixteen.mkv"
        );
    }

    #[test]
    fn an_episode_without_a_season_builds_no_path_and_raises_tv_unmapped() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(None, &[15], Some("Example Fifteen")))]);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.reviews, vec![ReviewReason::TvUnmapped]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn an_episode_with_a_season_but_no_episode_numbers_builds_no_path_and_raises_tv_unmapped() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[], Some("Example Fifteen")))]);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.reviews, vec![ReviewReason::TvUnmapped]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);

        // The owner's Assign titles with a season and no episodes sets the title confidence to 1.00, but it answers only
        // the plan's tv_unmapped: the naming step finds the title still has no episode number and raises it again.
        let overrides = Overrides {
            titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Episodes { season: 3, episodes: vec![] } }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.reviews, vec![ReviewReason::TvUnmapped]);
        assert_eq!(decision.confidences.title, 1.00);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn the_owners_season_fills_a_planned_episode_without_one() {
        let disc = office_disc();
        let mut plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(None, &[15], Some("Example Fifteen")))]);
        plan.reviews = vec![ReviewReason::TvUnmapped];
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides { season: Some(3), ..Overrides::default() };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E15 - Example Fifteen.mkv"
        );
        assert_eq!(decision.reviews, vec![ReviewReason::TvUnmapped]);
        assert_eq!(decision.confidences.title, 0.98);
    }

    // ---- episode_unlisted (phase 4 pull request 2, Task 2; T42-R1) ----

    /// A season of the show's record: `count` as `/tv/{id}` gives it, and the episodes of its season answer.
    fn season(number: u32, count: Option<u32>, episodes: &[u32]) -> TmdbSeason {
        TmdbSeason {
            season_number: number,
            episode_count: count,
            episodes: episodes
                .iter()
                .map(|episode| TmdbEpisode { episode_number: *episode, name: None, runtime: Some(22) })
                .collect(),
        }
    }

    /// As `season`, its episodes given with their names.
    fn named_season(number: u32, episodes: &[(u32, &str)]) -> TmdbSeason {
        let numbers: Vec<u32> = episodes.iter().map(|&(episode, _)| episode).collect();
        let mut named = season(number, None, &numbers);
        for (listed, &(_, name)) in named.episodes.iter_mut().zip(episodes) {
            listed.name = Some(name.to_string());
        }
        named
    }

    /// The show's record with the given seasons.
    fn show_with(seasons: Vec<TmdbSeason>) -> TmdbRecord {
        TmdbRecord { seasons, ..office_record() }
    }

    /// The show's record whose season 1 answer lists episodes 1 to 3.
    fn season_1_of_3() -> TmdbRecord {
        show_with(vec![season(1, Some(3), &[1, 2, 3])])
    }

    /// Title 0 of the TV disc, mapped as `role`, decided with `record` and the given overrides.
    fn decided_episode(role: PlannedRole, record: &TmdbRecord, overrides: Option<&Overrides>) -> FileDecision {
        decided_planned(role, record, overrides, |_| {})
    }

    /// As `decided_episode`, with the planned title changed by `change` first.
    fn decided_planned(
        role: PlannedRole,
        record: &TmdbRecord,
        overrides: Option<&Overrides>,
        change: impl Fn(&mut PlannedTitle),
    ) -> FileDecision {
        let disc = office_disc();
        let mut plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, role)]);
        change(&mut plan.titles[0]);
        let library = LibraryFacts::default();
        let settings = settings();
        let mut input = inputs(&plan, &disc, 0, Some(record), &library, &settings);
        input.overrides = overrides;
        decide(&input).unwrap()
    }

    /// Gives the planned title the length of two of the season's episodes.
    fn two_long(planned: &mut PlannedTitle) {
        planned.seconds = Some(2 * 22 * 60);
    }

    #[test]
    fn an_episode_the_season_answer_does_not_list_is_held() {
        let decision = decided_episode(episode_role(Some(1), &[4], Some("Example Four")), &season_1_of_3(), None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeUnlisted]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(decision.confidences.title, 0.98);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 01\The Office (2005) - S01E04 - Example Four.mkv"
        );
        assert!(decision.notes.is_empty(), "{:?}", decision.notes);
        assert_eq!(decision.unlisted, Some(UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) }));
    }

    #[test]
    fn an_episode_the_season_answer_lists_raises_nothing() {
        let decision = decided_episode(episode_role(Some(1), &[3], None), &season_1_of_3(), None);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
        assert_eq!(decision.unlisted, None);
    }

    #[test]
    fn a_two_episode_title_with_one_number_unlisted_is_held() {
        let decision = decided_episode(episode_role(Some(1), &[3, 4], None), &season_1_of_3(), None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeUnlisted]);
        assert!(decision.path.is_some());
        assert_eq!(decision.unlisted, Some(UnlistedEpisode { season: 1, episodes: vec![3, 4], listed: Some(3) }));
        // Both listed: nothing.
        let decision = decided_planned(episode_role(Some(1), &[2, 3], None), &season_1_of_3(), None, two_long);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
    }

    #[test]
    fn a_season_the_record_does_not_list_is_held() {
        let decision = decided_episode(episode_role(Some(2), &[1], None), &season_1_of_3(), None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeUnlisted]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(decision.unlisted, Some(UnlistedEpisode { season: 2, episodes: vec![1], listed: None }));
    }

    #[test]
    fn a_season_whose_answer_is_not_in_hand_raises_nothing() {
        let record = show_with(vec![season(1, Some(3), &[])]);
        let decision = decided_episode(episode_role(Some(1), &[4], None), &record, None);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.unlisted, None);
    }

    #[test]
    fn a_record_that_lists_no_season_raises_nothing() {
        let decision = decided_episode(episode_role(Some(1), &[4], None), &show_with(vec![]), None);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.unlisted, None);
    }

    #[test]
    fn season_0_is_checked_like_any_season() {
        let record = show_with(vec![season(0, Some(2), &[1, 2]), season(1, Some(3), &[1, 2, 3])]);
        let decision = decided_episode(episode_role(Some(0), &[3], None), &record, None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeUnlisted]);
        assert_eq!(decision.unlisted, Some(UnlistedEpisode { season: 0, episodes: vec![3], listed: Some(2) }));
        let decision = decided_episode(episode_role(Some(0), &[2], None), &record, None);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        // A record that lists season 1 only does not list the specials.
        let decision = decided_episode(episode_role(Some(0), &[1], None), &season_1_of_3(), None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeUnlisted]);
    }

    #[test]
    fn a_suggested_or_remembered_episode_is_not_checked() {
        let role = episode_role(Some(1), &[4], None);
        let suggested = decided_planned(role.clone(), &season_1_of_3(), None, |planned| planned.suggested = true);
        assert!(!suggested.reviews.contains(&ReviewReason::EpisodeUnlisted), "{:?}", suggested.reviews);
        assert_eq!(suggested.unlisted, None);
        let remembered = decided_planned(role, &season_1_of_3(), None, |planned| planned.remembered = true);
        assert!(!remembered.reviews.contains(&ReviewReason::EpisodeUnlisted), "{:?}", remembered.reviews);
        assert_eq!(remembered.unlisted, None);
    }

    #[test]
    fn an_episode_the_owner_assigned_is_not_checked() {
        let overrides = Overrides {
            titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Episodes { season: 1, episodes: vec![4] } }],
            ..Overrides::default()
        };
        let decision = decided_episode(episode_role(Some(1), &[4], None), &season_1_of_3(), Some(&overrides));
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.unlisted, None);
        assert_eq!(decision.confidences.title, 1.00);
    }

    /// `office_disc`'s title 0 planned with `role`, a suggestion when `suggested`.
    fn planned_episode(role: PlannedRole, suggested: bool) -> PlannedTitle {
        let mut planned = plan_of(&office_disc(), Kind::Tv, Some(OFFICE), &[(0, role)]).titles[0].clone();
        planned.suggested = suggested;
        planned
    }

    /// The owner's Assign titles giving title 0 `role`.
    fn assigning(role: TitleRole) -> Overrides {
        Overrides { titles: vec![TitleOverrideEntry { title: 0, role }], ..Overrides::default() }
    }

    #[test]
    fn a_title_named_as_a_database_gave_it_is_filed_under_the_planned_episode() {
        let planned = planned_episode(episode_role(Some(1), &[2, 3], Some("Second and Third")), false);
        let answers = assigning(TitleRole::Episodes { season: 1, episodes: vec![2, 3] });
        assert_eq!(filed_role(&planned, Some(&answers)), Ok(episode_role(Some(1), &[2, 3], Some("Second and Third"))));
    }

    #[test]
    fn a_title_a_database_gave_with_no_season_is_filed_with_its_name_and_the_owners_season() {
        let planned = planned_episode(episode_role(None, &[2, 3], Some("Second and Third")), false);
        let answers = assigning(TitleRole::Episodes { season: 1, episodes: vec![2, 3] });
        assert_eq!(filed_role(&planned, Some(&answers)), Ok(episode_role(Some(1), &[2, 3], Some("Second and Third"))));
    }

    #[test]
    fn a_title_given_other_numbers_is_filed_under_the_owners_role() {
        let planned = planned_episode(episode_role(Some(1), &[4], Some("Fourth")), false);
        let answers = assigning(TitleRole::Episodes { season: 1, episodes: vec![5] });
        assert_eq!(filed_role(&planned, Some(&answers)), Ok(episode_role(Some(1), &[5], None)));
        let answers = assigning(TitleRole::Episodes { season: 2, episodes: vec![4] });
        assert_eq!(filed_role(&planned, Some(&answers)), Ok(episode_role(Some(2), &[4], None)));
    }

    #[test]
    fn a_suggestion_named_as_suggested_is_filed_under_the_owners_role() {
        // T43-E20: an answered two-episode title files with no name.
        let planned = planned_episode(episode_role(Some(1), &[2, 3], Some("Second and Third")), true);
        let answers = assigning(TitleRole::Episodes { season: 1, episodes: vec![2, 3] });
        assert_eq!(filed_role(&planned, Some(&answers)), Ok(episode_role(Some(1), &[2, 3], None)));
    }

    #[test]
    fn a_title_the_answers_leave_out_or_ignore_is_still_not_filed() {
        let planned = planned_episode(episode_role(Some(1), &[1], Some("First")), false);
        let other = Overrides {
            titles: vec![TitleOverrideEntry { title: 7, role: TitleRole::Episodes { season: 1, episodes: vec![1] } }],
            ..Overrides::default()
        };
        let key = &planned.key;
        assert_eq!(
            filed_role(&planned, Some(&other)),
            Err(format!("the owner's Assign titles does not name title 0 ({key}), so nothing is filed for it"))
        );
        assert_eq!(
            filed_role(&planned, Some(&assigning(TitleRole::Ignored))),
            Err(format!("the owner's Assign titles ignores title 0 ({key}), so nothing is filed for it"))
        );
    }

    #[test]
    fn a_film_is_never_checked() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let mut record = film_record(12345, "Film", 2010, Some("tt0012345"));
        record.seasons = vec![season(1, Some(3), &[1, 2, 3])];
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert!(!decision.reviews.contains(&ReviewReason::EpisodeUnlisted), "{:?}", decision.reviews);
        assert_eq!(decision.unlisted, None);
    }

    #[test]
    fn unlisted_is_set_exactly_when_episode_unlisted_is_raised() {
        let cases = [
            (episode_role(Some(1), &[4], None), season_1_of_3()),
            (episode_role(Some(1), &[1], None), season_1_of_3()),
            (episode_role(Some(2), &[1], None), season_1_of_3()),
            (episode_role(Some(1), &[4], None), show_with(vec![])),
            (episode_role(None, &[4], None), season_1_of_3()),
            (episode_role(Some(1), &[], None), season_1_of_3()),
        ];
        for (role, record) in cases {
            let decision = decided_episode(role.clone(), &record, None);
            assert_eq!(
                decision.unlisted.is_some(),
                decision.reviews.contains(&ReviewReason::EpisodeUnlisted),
                "{role:?}: {decision:?}"
            );
        }
    }

    #[test]
    fn a_decision_without_unlisted_writes_no_key_and_one_without_the_key_reads() {
        let decision = decided_episode(episode_role(Some(1), &[1], None), &season_1_of_3(), None);
        let written = serde_json::to_value(&decision).unwrap();
        assert!(written.get("unlisted").is_none(), "{written}");
        let read: FileDecision = serde_json::from_value(written).unwrap();
        assert_eq!(read, decision);
        // A held one writes the key and reads back the same.
        let held = decided_episode(episode_role(Some(2), &[1, 2], None), &season_1_of_3(), None);
        let written = serde_json::to_value(&held).unwrap();
        assert_eq!(written["unlisted"], json!({"season": 2, "episodes": [1, 2], "listed": null}));
        assert_eq!(serde_json::from_value::<FileDecision>(written).unwrap(), held);
    }

    // ---- episode_misnumbered (phase 4b, PU-2) ----

    /// The show's record whose season 1 answer lists three episodes by name.
    fn season_1_by_name() -> TmdbRecord {
        show_with(vec![named_season(1, &[(1, "The Train Job"), (2, "Bushwhacked"), (11, "Serenity")])])
    }

    #[test]
    fn an_episode_with_another_episodes_name_is_held() {
        let decision = decided_episode(episode_role(Some(1), &[1], Some("Serenity")), &season_1_by_name(), None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeMisnumbered]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(decision.confidences.title, 0.98);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 01\The Office (2005) - S01E01 - Serenity.mkv"
        );
        let held = MisnumberedEpisode { season: 1, episodes: vec![1], name: "Serenity".to_string(), fitting: vec![11] };
        assert_eq!(decision.misnumbered, Some(held));
    }

    #[test]
    fn an_episode_with_its_own_name_a_new_name_or_none_raises_nothing() {
        for (number, name) in [(1, Some("The Train Job")), (2, Some("The Message")), (2, None)] {
            let decision = decided_episode(episode_role(Some(1), &[number], name), &season_1_by_name(), None);
            assert!(decision.reviews.is_empty(), "{name:?}: {:?}", decision.reviews);
            assert_eq!(decision.misnumbered, None);
        }
    }

    #[test]
    fn a_title_of_two_episodes_is_compared_name_by_name_in_thediscdbs_order() {
        let listed = [(1, "The Train Job"), (2, "Bushwhacked"), (11, "Serenity"), (12, "Trash")];
        let record = show_with(vec![named_season(1, &listed)]);
        let own = episode_role(Some(1), &[2, 1], Some("Bushwhacked / The Train Job"));
        let decision = decided_planned(own, &record, None, two_long);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        let others = episode_role(Some(1), &[2, 1], Some("Trash / Serenity"));
        let decision = decided_episode(others, &record, None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeMisnumbered]);
        let name = "Trash / Serenity".to_string();
        let held = MisnumberedEpisode { season: 1, episodes: vec![1, 2], name, fitting: vec![12, 11] };
        assert_eq!(decision.misnumbered, Some(held));
    }

    #[test]
    fn the_owners_title_answers_and_a_remembered_title_are_not_checked() {
        let role = episode_role(Some(1), &[1], Some("Serenity"));
        let overrides = assigning(TitleRole::Episodes { season: 1, episodes: vec![1] });
        let answered = decided_episode(role.clone(), &season_1_by_name(), Some(&overrides));
        assert!(answered.reviews.is_empty(), "{:?}", answered.reviews);
        assert_eq!(answered.misnumbered, None);
        let remembered = decided_planned(role, &season_1_by_name(), None, |planned| planned.remembered = true);
        assert!(!remembered.reviews.contains(&ReviewReason::EpisodeMisnumbered), "{:?}", remembered.reviews);
        assert_eq!(remembered.misnumbered, None);
    }

    #[test]
    fn a_suggested_title_is_not_checked() {
        let role = episode_role(Some(1), &[1], Some("Serenity"));
        let suggested = decided_planned(role, &season_1_by_name(), None, |planned| planned.suggested = true);
        assert!(!suggested.reviews.contains(&ReviewReason::EpisodeMisnumbered), "{:?}", suggested.reviews);
        assert_eq!(suggested.misnumbered, None);
    }

    #[test]
    fn a_season_that_is_not_in_hand_raises_nothing() {
        // The season's answer holds no episode.
        let record = show_with(vec![season(1, Some(3), &[])]);
        let decision = decided_episode(episode_role(Some(1), &[1], Some("Serenity")), &record, None);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.misnumbered, None);
        // The record does not list the season, which is `episode_unlisted`'s alone.
        let role = episode_role(Some(2), &[1], Some("Serenity"));
        let decision = decided_episode(role, &season_1_by_name(), None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeUnlisted]);
        assert_eq!(decision.misnumbered, None);
    }

    #[test]
    fn a_number_tmdb_does_not_list_with_another_episodes_name_has_both_reasons() {
        let decision = decided_episode(episode_role(Some(1), &[4], Some("Serenity")), &season_1_by_name(), None);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeUnlisted, ReviewReason::EpisodeMisnumbered]);
        assert_eq!(decision.unlisted, Some(UnlistedEpisode { season: 1, episodes: vec![4], listed: Some(3) }));
        let held = MisnumberedEpisode { season: 1, episodes: vec![4], name: "Serenity".to_string(), fitting: vec![11] };
        assert_eq!(decision.misnumbered, Some(held));
    }

    #[test]
    fn misnumbered_is_set_exactly_when_episode_misnumbered_is_raised() {
        let cases = [
            episode_role(Some(1), &[1], Some("Serenity")),
            episode_role(Some(1), &[1], Some("The Train Job")),
            episode_role(Some(1), &[4], Some("Serenity")),
            episode_role(Some(2), &[1], Some("Serenity")),
            episode_role(None, &[1], Some("Serenity")),
            episode_role(Some(1), &[], Some("Serenity")),
        ];
        for role in cases {
            let decision = decided_episode(role.clone(), &season_1_by_name(), None);
            assert_eq!(
                decision.misnumbered.is_some(),
                decision.reviews.contains(&ReviewReason::EpisodeMisnumbered),
                "{role:?}: {decision:?}"
            );
        }
    }

    #[test]
    fn a_decision_without_misnumbered_writes_no_key_and_one_without_the_key_reads() {
        let role = episode_role(Some(1), &[1], Some("The Train Job"));
        let decision = decided_episode(role, &season_1_by_name(), None);
        let written = serde_json::to_value(&decision).unwrap();
        assert!(written.get("misnumbered").is_none(), "{written}");
        let read: FileDecision = serde_json::from_value(written).unwrap();
        assert_eq!(read, decision);
        // A held one writes the key and reads back the same.
        let held = decided_episode(episode_role(Some(1), &[1], Some("Serenity")), &season_1_by_name(), None);
        let written = serde_json::to_value(&held).unwrap();
        let key = json!({"season": 1, "episodes": [1], "name": "Serenity", "fitting": [11]});
        assert_eq!(written["misnumbered"], key);
        assert_eq!(serde_json::from_value::<FileDecision>(written).unwrap(), held);
    }

    // ---- episode_length_off (phase 4b, PU-2) ----

    /// Gives the planned title a running time of 10 minutes; the season's episodes run 22.
    fn ten_minutes(planned: &mut PlannedTitle) {
        planned.seconds = Some(600);
    }

    #[test]
    fn a_mapped_episode_far_off_its_length_is_held() {
        let role = episode_role(Some(1), &[1], Some("The Train Job"));
        let decision = decided_planned(role, &season_1_by_name(), None, ten_minutes);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeLengthOff]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(decision.confidences.title, 0.98);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 01\The Office (2005) - S01E01 - The Train Job.mkv"
        );
        let held = OffLength { season: 1, episodes: vec![1], seconds: 600, listed_min: 22 };
        assert_eq!(decision.off_length, Some(held));
    }

    #[test]
    fn an_owners_a_remembered_and_a_suggested_title_are_not_measured() {
        let role = episode_role(Some(1), &[1], Some("The Train Job"));
        let overrides = assigning(TitleRole::Episodes { season: 1, episodes: vec![1] });
        let record = season_1_by_name();
        let decisions = [
            decided_planned(role.clone(), &record, Some(&overrides), ten_minutes),
            decided_planned(role.clone(), &record, None, |planned| {
                ten_minutes(planned);
                planned.remembered = true;
            }),
            decided_planned(role, &record, None, |planned| {
                ten_minutes(planned);
                planned.suggested = true;
            }),
        ];
        for decision in decisions {
            assert!(!decision.reviews.contains(&ReviewReason::EpisodeLengthOff), "{:?}", decision.reviews);
            assert_eq!(decision.off_length, None);
        }
    }

    #[test]
    fn a_title_with_another_episodes_name_is_held_for_the_name_alone() {
        // The length would be compared with a wrong number there, so it is not said.
        let role = episode_role(Some(1), &[1], Some("Serenity"));
        let decision = decided_planned(role, &season_1_by_name(), None, ten_minutes);
        assert_eq!(decision.reviews, vec![ReviewReason::EpisodeMisnumbered]);
        assert_eq!(decision.off_length, None);
    }

    #[test]
    fn a_decision_without_off_length_writes_no_key_and_one_without_the_key_reads() {
        let role = episode_role(Some(1), &[1], Some("The Train Job"));
        let decision = decided_episode(role.clone(), &season_1_by_name(), None);
        let written = serde_json::to_value(&decision).unwrap();
        assert!(written.get("off_length").is_none(), "{written}");
        let read: FileDecision = serde_json::from_value(written).unwrap();
        assert_eq!(read, decision);
        // A held one writes the key and reads back the same.
        let held = decided_planned(role, &season_1_by_name(), None, ten_minutes);
        let written = serde_json::to_value(&held).unwrap();
        let key = json!({"season": 1, "episodes": [1], "seconds": 600, "listed_min": 22});
        assert_eq!(written["off_length"], key);
        assert_eq!(serde_json::from_value::<FileDecision>(written).unwrap(), held);
    }

    // ---- film_too_short (phase 4b, PU-1) ----

    /// Rule 1's plan of `film_disc`'s titles, each given the length in seconds beside it, against a film TMDb says runs
    /// `runtime` minutes. The first is the film, any other a second cut; `change` changes the plan's titles before the
    /// first is decided with the given overrides.
    fn decided_film(
        lengths: &[(u32, u32)],
        runtime: Option<u32>,
        overrides: Option<&Overrides>,
        change: impl Fn(&mut [PlannedTitle]),
    ) -> FileDecision {
        let disc = film_disc();
        let roles: Vec<(u32, PlannedRole)> = lengths
            .iter()
            .enumerate()
            .map(|(at, (number, _))| (*number, feature_role((at > 0).then_some("Extended Cut"))))
            .collect();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &roles);
        for (planned, (_, seconds)) in plan.titles.iter_mut().zip(lengths) {
            planned.seconds = Some(*seconds);
        }
        change(&mut plan.titles);
        let record = TmdbRecord { runtime, ..film_record(12345, "Film", 2010, Some("tt0012345")) };
        let library = LibraryFacts::default();
        let settings = settings();
        let mut input = inputs(&plan, &disc, lengths[0].0, Some(&record), &library, &settings);
        input.overrides = overrides;
        decide(&input).unwrap()
    }

    /// 1 h 46 min of a film TMDb says runs 2 h 59 min.
    const HALF: ShortFilm = ShortFilm { seconds: 6360, runtime_min: 179 };

    #[test]
    fn a_film_far_under_tmdbs_running_time_is_held() {
        let decision = decided_film(&[(0, 6360)], Some(179), None, |_| {});
        assert_eq!(decision.reviews, vec![ReviewReason::FilmTooShort]);
        assert_eq!(decision.short, Some(HALF));
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(decision.confidences.title, 0.98);
        assert_eq!(path_of(&decision), FILM_PATH);
    }

    #[test]
    fn a_short_film_beside_a_long_enough_one_raises_nothing() {
        let decision = decided_film(&[(0, 6360), (1, 9000)], Some(179), None, |_| {});
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.short, None);
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn a_title_that_is_not_filed_as_the_film_does_not_clear_a_short_one() {
        let lengths = [(0, 6360), (1, 9000)];
        let unwanted = decided_film(&lengths, Some(179), None, |titles| titles[1].role = PlannedRole::NotWanted);
        assert_eq!((unwanted.reviews, unwanted.short), (vec![ReviewReason::FilmTooShort], Some(HALF)));
        let extra = decided_film(&lengths, Some(179), None, |titles| titles[1].role = extra_role());
        assert_eq!((extra.reviews, extra.short), (vec![ReviewReason::FilmTooShort], Some(HALF)));
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 0, role: TitleRole::Feature },
                TitleOverrideEntry { title: 1, role: TitleRole::Ignored },
            ],
            ..Overrides::default()
        };
        let ignored = decided_film(&lengths, Some(179), Some(&overrides), |_| {});
        assert_eq!((ignored.reviews, ignored.short), (vec![ReviewReason::FilmTooShort], Some(HALF)));
    }

    #[test]
    fn the_owners_title_answers_do_not_clear_a_short_film() {
        // As planned before the answers, and as the plan made again with them marks its titles (T34-R6).
        for remembered in [false, true] {
            let decision = decided_film(&[(0, 6360)], Some(179), Some(&assigning(TitleRole::Feature)), |titles| {
                titles[0].remembered = remembered
            });
            assert_eq!(decision.reviews, vec![ReviewReason::FilmTooShort], "remembered {remembered}");
            assert_eq!(decision.short, Some(HALF));
            assert_eq!(decision.disposition, Disposition::NeedsReview);
            assert_eq!(decision.confidences.title, 1.00);
        }
    }

    #[test]
    fn a_remembered_film_is_not_held_for_its_length() {
        // Answers for tracks alone name neither the film nor its titles.
        let tracks = Overrides {
            audio: vec![AudioTrackOverride {
                title: 0,
                stream: 1,
                action: AudioOverride::Keep { order: Some(0), default: true },
            }],
            ..Overrides::default()
        };
        for overrides in [None, Some(&tracks)] {
            let decision = decided_film(&[(0, 6360)], Some(179), overrides, |titles| titles[0].remembered = true);
            assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
            assert_eq!(decision.short, None);
            assert_eq!(decision.disposition, Disposition::AutoFile);
        }
    }

    #[test]
    fn a_remembered_film_the_owner_names_is_held_for_its_length() {
        let named = Overrides { identity: Some(FILM), ..Overrides::default() };
        let decision = decided_film(&[(0, 6360)], Some(179), Some(&named), |titles| titles[0].remembered = true);
        assert_eq!(decision.reviews, vec![ReviewReason::FilmTooShort]);
        assert_eq!(decision.short, Some(HALF));
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(decision.confidences.identity, 1.00);
    }

    #[test]
    fn a_record_without_a_running_time_raises_nothing() {
        for runtime in [None, Some(0)] {
            let decision = decided_film(&[(0, 6360)], runtime, None, |_| {});
            assert!(decision.reviews.is_empty(), "{runtime:?}: {:?}", decision.reviews);
            assert_eq!(decision.short, None);
            assert_eq!(decision.disposition, Disposition::AutoFile);
        }
    }

    #[test]
    fn an_episode_is_never_a_short_film() {
        // Under a show's record: its running time is no film's.
        let record = TmdbRecord { runtime: Some(179), ..office_record() };
        let decision = decided_episode(episode_role(Some(3), &[15], None), &record, None);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.short, None);
        assert_eq!(decision.disposition, Disposition::AutoFile);
        // Under a film's record, beside a title filed as the film, which is short.
        let beside = decided_film(&[(0, 6360), (1, 6360)], Some(179), None, |titles| {
            titles[0].role = episode_role(Some(3), &[15], None)
        });
        assert!(beside.reviews.is_empty(), "{:?}", beside.reviews);
        assert_eq!(beside.short, None);
    }

    #[test]
    fn a_decision_without_a_short_film_writes_no_key() {
        let decision = decided_film(&[(0, 6360)], Some(119), None, |_| {});
        let written = serde_json::to_value(&decision).unwrap();
        assert!(written.get("short").is_none(), "{written}");
        assert_eq!(serde_json::from_value::<FileDecision>(written).unwrap(), decision);
        // A held one writes the key and reads back the same.
        let held = decided_film(&[(0, 6360)], Some(179), None, |_| {});
        let written = serde_json::to_value(&held).unwrap();
        assert_eq!(written["short"], json!({"seconds": 6360, "runtime_min": 179}));
        assert_eq!(serde_json::from_value::<FileDecision>(written).unwrap(), held);
    }

    #[test]
    fn the_owners_episode_assignment_names_the_file_and_sets_the_title_confidence_to_100() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(1, episode_role(None, &[1], None))]);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            titles: vec![TitleOverrideEntry { title: 1, role: TitleRole::Episodes { season: 3, episodes: vec![16] } }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 1, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E16 - Example Sixteen.mkv"
        );
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 1.00, track: 0.90 });
        assert!(decision.reviews.is_empty());
    }

    #[test]
    fn without_a_tv_root_no_episode_path_is_built() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[15], Some("Example Fifteen")))]);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = Settings { movies_root: Some(MOVIES.to_string()), ..Settings::default() };
        assert_eq!(settings.tv_root, None);
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.path, None);
        assert!(decision.reviews.is_empty());
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn a_file_decision_writes_its_fields_in_order_and_round_trips_through_json() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        let value = serde_json::to_value(&decision).unwrap();
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "title_key",
                "audio",
                "subtitles",
                "layout",
                "resolution",
                "edition",
                "path",
                "confidences",
                "reviews",
                "notes",
                "read_errors",
                "disposition",
            ]
        );
        assert_eq!(value["edition"], Value::Null);
        assert_eq!(value["confidences"], json!({"identity": 0.95, "title": 0.98, "track": 0.90}));
        assert_eq!(value["disposition"], json!("auto_file"));
        let back: FileDecision = serde_json::from_value(value).unwrap();
        assert_eq!(back, decision);
    }

    #[test]
    fn the_owners_set_identity_brings_the_original_language_into_the_audio_rule() {
        // Planned with identity_unknown (English only), then given a Spanish film's identity at the disposition gate.
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, None, &[(2, feature_role(None))]);
        plan.identity.step = IdentityStep::Nothing;
        plan.identity.original_language = None;
        plan.identity_confidence = 0.0;
        plan.reviews = vec![ReviewReason::IdentityUnknown];
        plan.wanted = wanted_languages(None);
        let spanish_film = TmdbIdentity { kind: TmdbKind::Movie, id: 54321 };
        let record = TmdbRecord {
            original_language: Some("es".to_string()),
            ..film_record(54321, "El Film", 2010, Some("tt0054321"))
        };
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides { identity: Some(spanish_film), ..Overrides::default() };
        let mut input = inputs(&plan, &disc, 2, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        // Title 2's Spanish Dolby Digital stereo (stream 2) is the original language: kept, first, default, original.
        assert_eq!(decision.audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), vec![2, 1]);
        let first = &decision.audio.kept[0];
        assert_eq!((first.stream, first.default, first.original), (2, true, true));
        assert!(!decision.audio.dropped.iter().any(|(stream, _)| *stream == 2), "{:?}", decision.audio.dropped);
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\El Film (2010) {tmdb-54321}\El Film (2010) {tmdb-54321} - 1080p.mkv"
        );
    }

    #[test]
    fn a_planned_title_the_owners_assign_titles_leaves_out_is_not_filed() {
        // Two structural rivals; the owner assigns only title 1, as a named cut. Assign titles wins whole, as in a re-plan.
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        plan.evidence.title_rule = Some(TitleRule::Structure);
        plan.title_confidence = 0.60;
        plan.mode = Mode::Copy;
        plan.reviews = vec![ReviewReason::MultipleFeatures];
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            titles: vec![TitleOverrideEntry { title: 1, role: TitleRole::Cut { edition: "Director's Cut".to_string() } }],
            ..Overrides::default()
        };
        let mut left_out = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        left_out.overrides = Some(&overrides);
        assert_eq!(
            decide(&left_out),
            Err("the owner's Assign titles does not name title 0 (t00-00800), so nothing is filed for it".to_string())
        );
        let mut named = inputs(&plan, &disc, 1, Some(&record), &library, &settings);
        named.overrides = Some(&overrides);
        let decision = decide(&named).unwrap();
        assert_eq!(decision.edition.as_deref(), Some("Director's Cut"));
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p Director's Cut.mkv"
        );
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn an_assigned_title_the_scan_lacks_is_left_out_of_the_editions() {
        // Task 7's `ignored_and_unknown_assigned_titles_are_left_out`, decided: the owner ignores title 0, assigns title 1
        // as the feature and names title 9, which the scan lacks. The re-plan leaves title 9 out and plans title 1 alone
        // with no edition; the decision files the same (Open point 32), never title 1 as a "Theatrical Cut" beside title 9.
        let disc = film_disc();
        assert!(disc.title(9).is_err());
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        plan.evidence.title_rule = Some(TitleRule::Structure);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 0, role: TitleRole::Ignored },
                TitleOverrideEntry { title: 1, role: TitleRole::Feature },
                TitleOverrideEntry { title: 9, role: TitleRole::Feature },
            ],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 1, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.edition, None);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p.mkv"
        );
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 1.00, track: 0.90 });
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn a_role_whose_kind_differs_from_the_records_builds_no_path() {
        let library = LibraryFacts::default();
        let settings = settings();
        // Episodes on a film's identity: a movie's TMDb ID never names a show folder.
        let film = film_disc();
        let movie_plan = plan_of(&film, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let film_rec = film_record(12345, "Film", 2010, Some("tt0012345"));
        let episodes = Overrides {
            titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Episodes { season: 1, episodes: vec![1] } }],
            ..Overrides::default()
        };
        let mut input = inputs(&movie_plan, &film, 0, Some(&film_rec), &library, &settings);
        input.overrides = Some(&episodes);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        // A feature on a show's identity: a show's TMDb ID never names a movie folder.
        let office = office_disc();
        let tv_plan = plan_of(&office, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[15], Some("Example Fifteen")))]);
        let show = office_record();
        let feature =
            Overrides { titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Feature }], ..Overrides::default() };
        let mut input = inputs(&tv_plan, &office, 0, Some(&show), &library, &settings);
        input.overrides = Some(&feature);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.path, None);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn the_owners_episode_assignment_on_a_movie_plan_files_under_tv_root_with_a_show_identity() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let overrides = Overrides {
            identity: Some(OFFICE),
            titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Episodes { season: 3, episodes: vec![15] } }],
            ..Overrides::default()
        };
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(decision.edition, None);
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E15 - Example Fifteen.mkv"
        );
        assert_eq!(decision.confidences, Confidences { identity: 1.00, title: 1.00, track: 0.90 });
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    #[test]
    fn an_earlier_filed_copy_name_is_used_at_decide_time() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts {
            earlier_edition_names: BTreeMap::from([("theatrical".to_string(), "Original".to_string())]),
            ..LibraryFacts::default()
        };
        let settings = settings();
        let decision = decide(&inputs(&plan, &disc, 0, Some(&record), &library, &settings)).unwrap();
        assert_eq!(decision.edition.as_deref(), Some("Original"));
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p Original.mkv"
        );
    }

    #[test]
    fn the_jellyfin_edition_style_writes_the_edition_after_the_resolution() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[(0, feature_role(Some("Theatrical Cut"))), (1, feature_role(Some("Unrated Cut")))],
        );
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = Settings { edition_style: EditionStyle::Jellyfin, ..settings() };
        let unrated = decide(&inputs(&plan, &disc, 1, Some(&record), &library, &settings)).unwrap();
        assert_eq!(
            path_of(&unrated),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 2160p Unrated Cut.mkv"
        );
    }

    #[test]
    fn keep_both_on_an_episode_puts_the_copy_label_after_the_episode_code() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(Some(3), &[15], Some("Example Fifteen")))]);
        let record = office_record();
        let library = LibraryFacts { path_collision: true, ..LibraryFacts::default() };
        let settings = settings();
        let plain = r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E15 - Example Fifteen.mkv";
        let overrides = answered(plain, Collision::KeepBoth);
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&overrides);
        let decision = decide(&input).unwrap();
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Shows\The Office (2005) {tmdb-2316}\Season 03\The Office (2005) - S03E15 2 - Example Fifteen.mkv"
        );
        assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    const FINGERPRINT: &str = "5b0f8a3c9d2e4f6071829a3b4c5d6e7f";

    fn sig(kind: StreamKind, language: &str, codec: Family, channels: Option<u32>) -> StreamSignature {
        StreamSignature { kind, language: Some(language.to_string()), codec, channels, position: 0 }
    }

    /// What `remember` reads for a job from before the choices whose plan applied `earlier`.
    fn after(earlier: &Remembered) -> Made<'_> {
        Made { earlier: Some(earlier), ..Made::default() }
    }

    /// Title `number` of the plan decided with no measured facts, under `overrides` when given.
    fn decided(
        plan: &Plan,
        disc: &Disc,
        number: u32,
        record: &TmdbRecord,
        overrides: Option<&Overrides>,
    ) -> FileDecision {
        let library = LibraryFacts::default();
        let settings = settings();
        let mut input = inputs(plan, disc, number, Some(record), &library, &settings);
        input.overrides = overrides;
        decide(&input).unwrap()
    }

    /// Title 0 of `two_episodes` (English DTS-HD MA 5.1 as stream 1, English Dolby Digital 2.0 as stream 2) decided
    /// with a menu map confirming stream 2 as a commentary, as the menu-alone tests of `tracks::audio` have the menu
    /// drop a confirmed commentary, and with `overrides`.
    fn decided_with_the_menu(overrides: Option<&Overrides>) -> FileDecision {
        let disc = two_episodes(&[(0, HD_VIDEO), (1, ENG_DTS_HD_MA_6CH), (2, ENG_AC3_2CH)]);
        let plan = two_episode_plan(&disc);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.audio.menu = BTreeMap::from([(
            2,
            crate::tracks::audio::MenuConfirmation {
                role: crate::menu::AudioRole::Commentary,
                choices: vec!["c010".to_string()],
                labels: vec!["AUDIO: Commentary by Person A".to_string()],
            },
        )]);
        input.overrides = overrides;
        decide(&input).unwrap()
    }

    /// The menu's outcome for each listed confirmation, as (stream, outcome).
    fn menu_outcomes(decision: &FileDecision) -> Vec<(u32, crate::tracks::audio::MenuOutcome)> {
        decision.audio.menu.iter().map(|applied| (applied.stream, applied.outcome)).collect()
    }

    #[test]
    fn an_owners_keep_answer_outranks_the_menus_word() {
        use crate::tracks::audio::MenuOutcome;
        // Without an answer the menu's word drops stream 2, as on main.
        let unanswered = decided_with_the_menu(None);
        assert_eq!(unanswered.audio.dropped, vec![(2, AudioDrop::Menu { role: crate::menu::AudioRole::Commentary })]);
        assert_eq!(unanswered.audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), vec![1]);
        assert_eq!(menu_outcomes(&unanswered), vec![(2, MenuOutcome::Dropped)]);
        // The owner's keep, and the owner's default, keep it though the menu confirms it as a commentary.
        for action in [
            AudioOverride::Keep { order: Some(1), default: false },
            AudioOverride::Keep { order: Some(0), default: true },
        ] {
            let overrides = Overrides {
                audio: vec![AudioTrackOverride { title: 0, stream: 2, action: action.clone() }],
                ..Overrides::default()
            };
            let answered = decided_with_the_menu(Some(&overrides));
            assert_eq!(answered.audio.dropped, Vec::new(), "{action:?}");
            let mut kept: Vec<u32> = answered.audio.kept.iter().map(|track| track.stream).collect();
            kept.sort();
            assert_eq!(kept, vec![1, 2], "{action:?}");
            assert_eq!(menu_outcomes(&answered), vec![(2, MenuOutcome::Overridden)], "{action:?}");
            if action == (AudioOverride::Keep { order: Some(0), default: true }) {
                let default: Vec<u32> = answered.audio.kept.iter().filter(|track| track.default).map(|track| track.stream).collect();
                assert_eq!(default, vec![2], "the stream answered default is the default track");
            }
        }
    }

    /// Final review (K-I1): a round that answers `default` on stream 1, then a later round that answers `default` on
    /// stream 2, both through `merged` as review.json keeps them: `decide` makes stream 2 the default track.
    #[test]
    fn a_later_default_answer_moves_the_default() {
        let disc = two_episodes(&[(0, HD_VIDEO), (1, ENG_DTS_HD_MA_6CH), (2, ENG_AC3_2CH)]);
        let plan = two_episode_plan(&disc);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let round = |stream, order| Overrides {
            audio: vec![AudioTrackOverride {
                title: 0,
                stream,
                action: AudioOverride::Keep { order: Some(order), default: true },
            }],
            ..Overrides::default()
        };
        let saved = Overrides::default().merged(&round(1, 0)).merged(&round(2, 1));
        let mut input = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        input.overrides = Some(&saved);
        let decided = decide(&input).unwrap();
        let default: Vec<u32> = decided.audio.kept.iter().filter(|track| track.default).map(|track| track.stream).collect();
        assert_eq!(default, vec![2]);
    }

    #[test]
    fn an_owners_drop_answer_and_the_menus_word_agree() {
        use crate::tracks::audio::MenuOutcome;
        // The owner's drop, and the owner's commentary, drop stream 2 with the owner's reason, not the menu's.
        for action in [AudioOverride::Drop, AudioOverride::Commentary] {
            let overrides = Overrides {
                audio: vec![AudioTrackOverride { title: 0, stream: 2, action: action.clone() }],
                ..Overrides::default()
            };
            let answered = decided_with_the_menu(Some(&overrides));
            assert_eq!(answered.audio.dropped, vec![(2, AudioDrop::Reviewed)], "{action:?}");
            assert_eq!(answered.audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), vec![1], "{action:?}");
            assert_eq!(menu_outcomes(&answered), vec![(2, MenuOutcome::NotKept)], "{action:?}");
        }
    }

    /// The list `remember` stores for scan title `title` of `disc`: its audio and subtitle stream signatures.
    fn list_of(disc: &Disc, title: u32) -> Option<Vec<StreamSignature>> {
        Some(stream_list(&disc.title(title).unwrap().streams))
    }

    #[test]
    fn remember_stores_the_list_for_an_ignored_title_too() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 0, role: TitleRole::Ignored },
                TitleOverrideEntry { title: 1, role: TitleRole::Feature },
            ],
            ..Overrides::default()
        };
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &overrides, &Made::default()).unwrap();
        let lists: Vec<Option<Vec<StreamSignature>>> = remembered.titles.iter().map(|title| title.streams.clone()).collect();
        assert_eq!(lists, vec![list_of(&disc, 0), list_of(&disc, 1)]);
        assert!(lists.iter().all(|list| list.as_ref().is_some_and(|list| !list.is_empty())), "{lists:?}");
    }

    #[test]
    fn remembering_leaves_extras_out() {
        let disc = film_disc();
        let film = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let with_extras =
            plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None)), (1, extra_role()), (4, extra_role())]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decision = decided(&film, &disc, 0, &record, None);
        let stored = |plan: &Plan, overrides: &Overrides| {
            remember(FINGERPRINT, &disc, plan, &[decision.clone()], overrides, &Made::default()).unwrap()
        };
        let nothing_said = Overrides::default();
        assert_eq!(stored(&with_extras, &nothing_said), stored(&film, &nothing_said));
        // Title 4 has no length, so it could not be stored at all.
        let named = |title: u32, role: TitleRole| TitleOverrideEntry { title, role };
        let answers = |titles: Vec<TitleOverrideEntry>| Overrides { titles, ..Overrides::default() };
        let film_alone = answers(vec![named(0, TitleRole::Feature)]);
        let named = answers(vec![
            named(0, TitleRole::Feature),
            named(1, TitleRole::Extra),
            named(4, TitleRole::Extra),
        ]);
        assert_eq!(stored(&with_extras, &named), stored(&film, &film_alone));
        assert_eq!(stored(&with_extras, &film_alone), stored(&film, &film_alone));
    }

    #[test]
    fn remember_stores_the_identity_every_planned_title_and_every_track_of_the_job() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decision = decided(&plan, &disc, 0, &record, None);
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &Made::default()).unwrap();
        assert_eq!(
            remembered,
            Remembered {
                fingerprint: FINGERPRINT.to_string(),
                tmdb: FILM,
                titles: vec![RememberedTitle {
                    source_file: Some("00800.mpls".to_string()),
                    dvd_title: None,
                    segment_map: "1,2,3".to_string(),
                    seconds: 7122,
                    role: TitleRole::Feature,
                    streams: Some(vec![
                        sig(StreamKind::Audio, "eng", Family::DtsHdMa, Some(6)),
                        sig(StreamKind::Subtitles, "eng", Family::Pgs, None),
                    ]),
                    audio: vec![AudioOverrideEntry {
                        signature: sig(StreamKind::Audio, "eng", Family::DtsHdMa, Some(6)),
                        action: AudioOverride::Keep { order: Some(0), default: true },
                        by: None,
                    }],
                    subtitles: vec![SubtitleOverrideEntry {
                        signature: sig(StreamKind::Subtitles, "eng", Family::Pgs, None),
                        action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
                        by: None,
                    }],
                }],
                by: None,
                keep: None,
            }
        );
    }

    #[test]
    fn a_remembered_file_round_trips_and_matches_its_title_and_streams_back() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decision = decided(&plan, &disc, 0, &record, None);
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &Made::default()).unwrap();
        let text = serde_json::to_string(&remembered).unwrap();
        let back: Remembered = serde_json::from_str(&text).unwrap();
        assert_eq!(back, remembered);
        assert_eq!(apply_titles(&back, &disc), BTreeMap::from([(0, &TitleRole::Feature)]));
        let title = disc.title(0).unwrap();
        let matched = matched_titles(&back, &disc);
        assert_eq!(
            apply_audio(&matched[&0].audio, &title.streams),
            BTreeMap::from([(1, &AudioOverride::Keep { order: Some(0), default: true })])
        );
        assert_eq!(
            apply_subtitles(&matched[&0].subtitles, &title.streams),
            BTreeMap::from([(2, &SubtitleOverride::Keep { role: SubtitleRole::Regular })])
        );
    }

    #[test]
    fn a_remembered_decision_applied_to_the_next_job_sets_the_track_confidence_to_100() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decision = decided(&plan, &disc, 0, &record, None);
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &Made::default()).unwrap();
        let library = LibraryFacts::default();
        let settings = settings();
        let matched = matched_titles(&remembered, &disc);
        let mut next = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        next.audio.remembered = Some(matched[&0].audio.as_slice());
        next.subtitles.remembered = Some(matched[&0].subtitles.as_slice());
        let again = decide(&next).unwrap();
        assert_eq!(again.audio.confidence, 1.00);
        assert_eq!(again.subtitles.confidence, 1.00);
        assert_eq!(again.confidences, Confidences { identity: 0.95, title: 0.98, track: 1.00 });
        assert_eq!(again.audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), vec![1]);
    }

    /// `film_disc`'s feature with two identical English PGS streams (`twin`), or with the second of them missing: the
    /// same playlist, segment map and duration, so a remembered title matches both scans.
    fn twin_pgs_disc(twin: bool) -> Disc {
        let both: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_DTS_HD_MA_6CH), (2, ENG_PGS), (3, ENG_PGS)];
        let one: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_DTS_HD_MA_6CH), (2, ENG_PGS)];
        let t0: &[(u32, &str)] =
            &[(2, "Film"), (8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00800.mpls"), (26, "1,2,3")];
        let text = scan_text(&[(1, "Blu-ray disc"), (2, "Film"), (32, "FILM")], &[(0, t0, if twin { both } else { one })]);
        disc(&parse(&text)).unwrap()
    }

    /// The answers remembered on the first rip, of `twin_pgs_disc(true)`: the audio stream kept as the default, the
    /// first PGS stream dropped, the second kept as regular.
    fn twin_pgs_answers() -> (Vec<AudioOverrideEntry>, Vec<SubtitleOverrideEntry>) {
        let first = twin_pgs_disc(true);
        let streams = &first.title(0).unwrap().streams;
        let keep = AudioOverride::Keep { order: Some(0), default: true };
        let regular = SubtitleOverride::Keep { role: SubtitleRole::Regular };
        (
            vec![AudioOverrideEntry { signature: signature(streams, 1), action: keep, by: None }],
            vec![
                SubtitleOverrideEntry { signature: signature(streams, 2), action: SubtitleOverride::Drop, by: None },
                SubtitleOverrideEntry { signature: signature(streams, 3), action: regular, by: None },
            ],
        )
    }

    fn kept_subtitles(decision: &FileDecision) -> Vec<(u32, SubtitleRole, &str)> {
        decision.subtitles.kept.iter().map(|track| (track.stream, track.role, track.decided_by.as_str())).collect()
    }

    #[test]
    fn a_remembered_list_that_matches_files_as_before() {
        let disc = twin_pgs_disc(true);
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let (audio, subtitles) = twin_pgs_answers();
        let mut next = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        next.audio.remembered = Some(audio.as_slice());
        next.subtitles.remembered = Some(subtitles.as_slice());
        let decision = decide(&next).unwrap();
        assert_eq!(decision.subtitles.dropped, vec![(2, SubtitleDrop::Remembered)]);
        assert_eq!(kept_subtitles(&decision), vec![(3, SubtitleRole::Regular, "remembered")]);
        assert_eq!(decision.confidences.track, 1.00);
        assert_eq!(decision.reviews, Vec::new());
        assert_eq!(decision.disposition, Disposition::AutoFile);
    }

    /// The owner's ruling of 2026-12-01 (phase 3's finding E-I3, ruling T32-E24): a second rip whose scan lacks one of
    /// two identical streams is held, and the stream left does not take the missing one's answer.
    #[test]
    fn a_remembered_list_that_differs_holds_the_title_and_applies_no_remembered_answer() {
        let disc = twin_pgs_disc(false);
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let (audio, subtitles) = twin_pgs_answers();
        let mut next = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        next.audio.remembered = Some(audio.as_slice());
        next.subtitles.remembered = Some(subtitles.as_slice());
        // What the answers do by signature alone: the stream left is at position 0, takes the drop given to the other
        // stream, every stream is covered and the job files.
        let by_signature = decide(&next).unwrap();
        assert_eq!(by_signature.subtitles.dropped, vec![(2, SubtitleDrop::Remembered)]);
        assert_eq!(by_signature.disposition, Disposition::AutoFile);
        // With the list known to differ, no remembered answer is applied and the title is held with its own reason,
        // though every confidence is at or above the threshold.
        next.remembered_differs = true;
        let decision = decide(&next).unwrap();
        assert_eq!(decision.reviews, vec![ReviewReason::RememberedStreamsDiffer]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(decision.subtitles.dropped, Vec::new());
        assert_eq!(kept_subtitles(&decision), vec![(2, SubtitleRole::Regular, "single")]);
        assert_eq!(decision.audio.dropped, Vec::new());
        assert_eq!(decision.audio.confidence, 0.95);
        assert_eq!(decision.subtitles.confidence, 0.90);
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 0.98, track: 0.90 });
        assert!(decision.confidences.track >= settings.auto_threshold);
    }

    #[test]
    fn the_owners_answers_still_apply_when_the_remembered_list_differs() {
        let disc = twin_pgs_disc(false);
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let library = LibraryFacts::default();
        let settings = settings();
        let (audio, subtitles) = twin_pgs_answers();
        let overrides = Overrides {
            subtitles: vec![SubtitleTrackOverride { title: 0, stream: 2, action: SubtitleOverride::Drop }],
            ..Overrides::default()
        };
        let mut next = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        next.audio.remembered = Some(audio.as_slice());
        next.subtitles.remembered = Some(subtitles.as_slice());
        next.remembered_differs = true;
        next.overrides = Some(&overrides);
        let decision = decide(&next).unwrap();
        assert_eq!(decision.subtitles.dropped, vec![(2, SubtitleDrop::Reviewed)]);
        assert_eq!(kept_subtitles(&decision), Vec::new());
        // The reason stands until the owner approves it at the gate, as every reason does (`job::blocks_filing`).
        assert_eq!(decision.reviews, vec![ReviewReason::RememberedStreamsDiffer]);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn a_dropped_track_is_remembered_as_a_drop() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(2, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decision = decided(&plan, &disc, 2, &record, None);
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &Made::default()).unwrap();
        assert_eq!(
            remembered.titles[0].audio,
            vec![
                AudioOverrideEntry {
                    signature: sig(StreamKind::Audio, "eng", Family::Ac3, Some(6)),
                    action: AudioOverride::Keep { order: Some(0), default: true },
                    by: None,
                },
                AudioOverrideEntry {
                    signature: sig(StreamKind::Audio, "spa", Family::Ac3, Some(2)),
                    action: AudioOverride::Drop,
                    by: None,
                },
            ]
        );
        assert_eq!(
            remembered.titles[0].subtitles,
            vec![
                SubtitleOverrideEntry {
                    signature: sig(StreamKind::Subtitles, "eng", Family::Pgs, None),
                    action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
                    by: None,
                },
                SubtitleOverrideEntry {
                    signature: sig(StreamKind::Subtitles, "spa", Family::Pgs, None),
                    action: SubtitleOverride::Drop,
                    by: None,
                },
            ]
        );
    }

    #[test]
    fn a_track_the_owner_marked_as_commentary_is_remembered_as_commentary() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(2, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        // Title 2's English Dolby Digital 5.1 (stream 1), which 8.6 keeps: only the owner's mark drops it.
        let overrides = Overrides {
            audio: vec![AudioTrackOverride { title: 2, stream: 1, action: AudioOverride::Commentary }],
            ..Overrides::default()
        };
        let decision = decided(&plan, &disc, 2, &record, Some(&overrides));
        assert!(decision.audio.dropped.contains(&(1, AudioDrop::Reviewed)), "{:?}", decision.audio.dropped);
        let remembered = remember(FINGERPRINT, &disc, &plan, &[decision], &overrides, &Made::default()).unwrap();
        assert!(
            remembered.titles[0].audio.contains(&AudioOverrideEntry {
                signature: sig(StreamKind::Audio, "eng", Family::Ac3, Some(6)),
                action: AudioOverride::Commentary,
                by: None,
            }),
            "{:?}",
            remembered.titles[0].audio
        );
    }

    #[test]
    fn a_subtitle_called_a_commentary_is_remembered_as_one() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(2, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let nothing = Overrides::default();
        let said = |action| Overrides {
            subtitles: vec![SubtitleTrackOverride { title: 2, stream: 3, action }],
            ..Overrides::default()
        };
        let stored = |decision: &FileDecision, overrides: &Overrides, earlier: Option<&Remembered>| {
            let made = Made { earlier, ..Made::default() };
            remember(FINGERPRINT, &disc, &plan, &[decision.clone()], overrides, &made).unwrap()
        };
        // What is stored for title 2's English and Spanish PGS streams (3 and 4), the kept ones first.
        let actions = |remembered: &Remembered| -> Vec<(String, SubtitleOverride)> {
            let entries = remembered.titles[0].subtitles.iter();
            entries.map(|entry| (entry.signature.language.clone().unwrap(), entry.action.clone())).collect()
        };
        let both = |english| vec![("eng".to_string(), english), ("spa".to_string(), SubtitleOverride::Drop)];
        // This review calls the English one so.
        let commentary = said(SubtitleOverride::Commentary);
        let decision = decided(&plan, &disc, 2, &record, Some(&commentary));
        assert!(decision.subtitles.dropped.contains(&(3, SubtitleDrop::Reviewed)), "{:?}", decision.subtitles.dropped);
        let first = stored(&decision, &commentary, None);
        assert_eq!(actions(&first), both(SubtitleOverride::Commentary));
        // The next rip has only the earlier file, which goes on saying so.
        let library = LibraryFacts::default();
        let settings = settings();
        let matched = matched_titles(&first, &disc);
        let mut next = inputs(&plan, &disc, 2, Some(&record), &library, &settings);
        next.subtitles.remembered = Some(matched[&2].subtitles.as_slice());
        let again = decide(&next).unwrap();
        assert!(again.subtitles.dropped.contains(&(3, SubtitleDrop::Remembered)), "{:?}", again.subtitles.dropped);
        assert_eq!(actions(&stored(&again, &nothing, Some(&first))), both(SubtitleOverride::Commentary));
        assert_eq!(actions(&stored(&again, &nothing, None)), both(SubtitleOverride::Drop));
        // This review's "drop" comes before the earlier file's word.
        let drop = said(SubtitleOverride::Drop);
        let decision = decided(&plan, &disc, 2, &record, Some(&drop));
        assert_eq!(actions(&stored(&decision, &drop, Some(&first))), both(SubtitleOverride::Drop));
        // A kept one, however it is known to be a commentary. Any other is kept in its role.
        let mut kept = decided(&plan, &disc, 2, &record, None);
        let keep = |role| SubtitleOverride::Keep { role };
        for (role, commentary, action) in [
            (SubtitleRole::Special, true, SubtitleOverride::Commentary),
            (SubtitleRole::Special, false, keep(SubtitleRole::Special)),
            (SubtitleRole::Further, false, keep(SubtitleRole::Further)),
            (SubtitleRole::Regular, false, keep(SubtitleRole::Regular)),
        ] {
            let track = &mut kept.subtitles.kept[0];
            (track.role, track.commentary) = (role, commentary);
            assert_eq!(actions(&stored(&kept, &nothing, None)), both(action));
        }
    }

    /// `film_disc`'s title 2 (English and Spanish Dolby Digital) planned as the feature, decided with `overrides`: the
    /// plan, the decision, and the Spanish stream's number (stream 2), which the audio rule drops.
    fn spanish_dropped(overrides: Option<&Overrides>) -> (Disc, Plan, FileDecision) {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(2, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decision = decided(&plan, &disc, 2, &record, overrides);
        assert!(decision.audio.dropped.iter().any(|(stream, _)| *stream == 2), "{:?}", decision.audio.dropped);
        (disc, plan, decision)
    }

    /// The remembered file of a first rip of `spanish_dropped`, in which the owner had marked the Spanish stream as
    /// commentary.
    fn earlier_with_spanish_commentary(disc: &Disc, plan: &Plan, decision: &FileDecision) -> Remembered {
        let mut earlier =
            remember(FINGERPRINT, disc, plan, &[decision.clone()], &Overrides::default(), &Made::default()).unwrap();
        let spanish = sig(StreamKind::Audio, "spa", Family::Ac3, Some(2));
        let entry = earlier.titles[0].audio.iter_mut().find(|entry| entry.signature == spanish).unwrap();
        assert_eq!(entry.action, AudioOverride::Drop);
        entry.action = AudioOverride::Commentary;
        earlier
    }

    /// The action stored for the Spanish stream of `remembered`'s first title.
    fn spanish_action(remembered: &Remembered) -> &AudioOverride {
        let spanish = sig(StreamKind::Audio, "spa", Family::Ac3, Some(2));
        &remembered.titles[0].audio.iter().find(|entry| entry.signature == spanish).unwrap().action
    }

    #[test]
    fn a_commentary_an_earlier_file_marked_stays_commentary() {
        let (disc, plan, decision) = spanish_dropped(None);
        let earlier = earlier_with_spanish_commentary(&disc, &plan, &decision);
        let decisions = [decision];
        let carried = remember(FINGERPRINT, &disc, &plan, &decisions, &Overrides::default(), &after(&earlier)).unwrap();
        assert_eq!(spanish_action(&carried), &AudioOverride::Commentary);
        let alone = remember(FINGERPRINT, &disc, &plan, &decisions, &Overrides::default(), &Made::default()).unwrap();
        assert_eq!(spanish_action(&alone), &AudioOverride::Drop);
    }

    #[test]
    fn an_earlier_commentary_is_not_carried_when_the_stream_list_differs() {
        let (disc, plan, decision) = spanish_dropped(None);
        let mut earlier = earlier_with_spanish_commentary(&disc, &plan, &decision);
        let extra = sig(StreamKind::Audio, "fra", Family::Ac3, Some(2));
        earlier.titles[0].streams.as_mut().unwrap().push(extra);
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &after(&earlier)).unwrap();
        assert_eq!(spanish_action(&remembered), &AudioOverride::Drop);
    }

    #[test]
    fn the_owners_answer_for_the_track_wins_over_the_earlier_file() {
        let overrides = Overrides {
            audio: vec![AudioTrackOverride { title: 2, stream: 2, action: AudioOverride::Drop }],
            ..Overrides::default()
        };
        let (disc, plan, decision) = spanish_dropped(Some(&overrides));
        let earlier = earlier_with_spanish_commentary(&disc, &plan, &decision);
        let remembered = remember(FINGERPRINT, &disc, &plan, &[decision], &overrides, &after(&earlier)).unwrap();
        assert_eq!(spanish_action(&remembered), &AudioOverride::Drop);
    }

    /// The remembered file of `film_disc` that holds title 0 as the feature and title 1 as `Ignored`.
    fn earlier_ignoring_title_1(disc: &Disc) -> Remembered {
        let plan = plan_of(disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 0, role: TitleRole::Feature },
                TitleOverrideEntry { title: 1, role: TitleRole::Ignored },
            ],
            ..Overrides::default()
        };
        remember(FINGERPRINT, disc, &plan, &[], &overrides, &Made::default()).unwrap()
    }

    #[test]
    fn titles_an_earlier_answer_ignored_are_carried_over() {
        let disc = film_disc();
        let earlier = earlier_ignoring_title_1(&disc);
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &Overrides::default(), &after(&earlier)).unwrap();
        assert_eq!(remembered.titles.len(), 2);
        assert_eq!(remembered.titles[0].role, TitleRole::Feature);
        assert_eq!(remembered.titles[1], earlier.titles[1]);
        assert_eq!(remembered.titles[1].role, TitleRole::Ignored);
    }

    #[test]
    fn an_ignored_title_the_new_file_already_holds_is_not_carried_twice() {
        let disc = film_disc();
        let earlier = earlier_ignoring_title_1(&disc);
        // The plan now files title 1, which the earlier file ignored.
        let roles = [(0, feature_role(None)), (1, feature_role(Some("Extended")))];
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &roles);
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &Overrides::default(), &after(&earlier)).unwrap();
        assert_eq!(remembered.titles.len(), 2);
        assert_eq!(remembered.titles[1].role, TitleRole::Cut { edition: "Extended".to_string() });
        assert_eq!(remembered.titles[1].source_file.as_deref(), Some("00801.mpls"));
    }

    #[test]
    fn an_answer_for_which_titles_to_file_carries_no_earlier_title() {
        let disc = film_disc();
        let earlier = earlier_ignoring_title_1(&disc);
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let overrides = Overrides {
            titles: vec![TitleOverrideEntry { title: 0, role: TitleRole::Feature }],
            ..Overrides::default()
        };
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &overrides, &after(&earlier)).unwrap();
        assert_eq!(remembered.titles.len(), 1);
        assert_eq!(remembered.titles[0].source_file.as_deref(), Some("00800.mpls"));
    }

    #[test]
    fn on_a_dvd_a_remembered_title_is_matched_back_by_its_dvd_title_number() {
        let disc = dvd_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decision = decided(&plan, &disc, 0, &record, None);
        assert_eq!(decision.title_key, "t00-title01");
        assert_eq!(decision.resolution.as_deref(), Some("480p"));
        assert_eq!(
            path_of(&decision),
            r"\\nas\media\Movies\Film (2010) {tmdb-12345}\Film (2010) {tmdb-12345} - 480p.mkv"
        );
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &Made::default()).unwrap();
        assert_eq!(
            remembered.titles,
            vec![RememberedTitle {
                source_file: None,
                dvd_title: Some("01".to_string()),
                segment_map: "1".to_string(),
                seconds: 5892,
                role: TitleRole::Feature,
                streams: list_of(&disc, 0),
                audio: remembered.titles[0].audio.clone(),
                subtitles: remembered.titles[0].subtitles.clone(),
            }]
        );
        assert_eq!(remembered.titles[0].audio.len(), 1);
        assert_eq!(apply_titles(&remembered, &disc), BTreeMap::from([(0, &TitleRole::Feature)]));
        assert!(!apply_titles(&remembered, &disc).contains_key(&1));
    }

    #[test]
    fn the_owners_assign_titles_is_remembered_whole_in_title_order() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[(0, feature_role(Some("Theatrical Cut"))), (1, feature_role(Some("Unrated Cut")))],
        );
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 1, role: TitleRole::Cut { edition: "Director's Cut".to_string() } },
                TitleOverrideEntry { title: 3, role: TitleRole::Ignored },
            ],
            ..Overrides::default()
        };
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &overrides, &Made::default()).unwrap();
        // Assign titles wins whole (choice 9): planned title 0, which it does not name, is not remembered.
        assert_eq!(
            remembered.titles,
            vec![
                RememberedTitle {
                    source_file: Some("00801.mpls".to_string()),
                    dvd_title: None,
                    segment_map: "1,2,4".to_string(),
                    seconds: 7570,
                    role: TitleRole::Cut { edition: "Director's Cut".to_string() },
                    streams: list_of(&disc, 1),
                    audio: vec![],
                    subtitles: vec![],
                },
                RememberedTitle {
                    source_file: Some("00803.mpls".to_string()),
                    dvd_title: None,
                    segment_map: "6".to_string(),
                    seconds: 5700,
                    role: TitleRole::Ignored,
                    streams: list_of(&disc, 3),
                    audio: vec![],
                    subtitles: vec![],
                },
            ]
        );
    }

    #[test]
    fn remember_leaves_out_an_assigned_title_the_scan_lacks() {
        // The overrides of Task 7's `ignored_and_unknown_assigned_titles_are_left_out`: title 9 is not in the scan, so it
        // is left out as the decision and the re-plan leave it out (choice 9), and the call succeeds.
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 0, role: TitleRole::Ignored },
                TitleOverrideEntry { title: 1, role: TitleRole::Feature },
                TitleOverrideEntry { title: 9, role: TitleRole::Feature },
            ],
            ..Overrides::default()
        };
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &overrides, &Made::default()).unwrap();
        assert_eq!(
            remembered.titles,
            vec![
                RememberedTitle {
                    source_file: Some("00800.mpls".to_string()),
                    dvd_title: None,
                    segment_map: "1,2,3".to_string(),
                    seconds: 7122,
                    role: TitleRole::Ignored,
                    streams: list_of(&disc, 0),
                    audio: vec![],
                    subtitles: vec![],
                },
                RememberedTitle {
                    source_file: Some("00801.mpls".to_string()),
                    dvd_title: None,
                    segment_map: "1,2,4".to_string(),
                    seconds: 7570,
                    role: TitleRole::Feature,
                    streams: list_of(&disc, 1),
                    audio: vec![],
                    subtitles: vec![],
                },
            ]
        );
    }

    #[test]
    fn planned_episodes_are_remembered_with_their_season_the_owners_season_filling_a_missing_one() {
        let disc = office_disc();
        let plan = plan_of(
            &disc,
            Kind::Tv,
            Some(OFFICE),
            &[
                (0, episode_role(Some(3), &[15], Some("Example Fifteen"))),
                (3, episode_role(None, &[12, 13], None)),
            ],
        );
        let overrides = Overrides { season: Some(3), ..Overrides::default() };
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &overrides, &Made::default()).unwrap();
        assert_eq!(remembered.tmdb, OFFICE);
        assert_eq!(
            remembered.titles,
            vec![
                RememberedTitle {
                    source_file: Some("00001.mpls".to_string()),
                    dvd_title: None,
                    segment_map: "1".to_string(),
                    seconds: 1297,
                    role: TitleRole::Episodes { season: 3, episodes: vec![15] },
                    streams: list_of(&disc, 0),
                    audio: vec![],
                    subtitles: vec![],
                },
                RememberedTitle {
                    source_file: Some("00004.mpls".to_string()),
                    dvd_title: None,
                    segment_map: "4".to_string(),
                    seconds: 2585,
                    role: TitleRole::Episodes { season: 3, episodes: vec![12, 13] },
                    streams: list_of(&disc, 3),
                    audio: vec![],
                    subtitles: vec![],
                },
            ]
        );
    }

    #[test]
    fn an_episode_without_a_season_cannot_be_remembered() {
        let disc = office_disc();
        let plan = plan_of(&disc, Kind::Tv, Some(OFFICE), &[(0, episode_role(None, &[15], None))]);
        assert_eq!(
            remember(FINGERPRINT, &disc, &plan, &[], &Overrides::default(), &Made::default()),
            Err("planned title 0 (t00-00001) has no season and episode numbers to remember: assign them first \
                 (spec 8.5)"
                .to_string())
        );
    }

    #[test]
    fn a_job_without_any_identity_cannot_be_remembered() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, None, &[(0, feature_role(None))]);
        assert_eq!(
            remember(FINGERPRINT, &disc, &plan, &[], &Overrides::default(), &Made::default()),
            Err("the job has no TMDb identity to remember: set its identity first (spec 11 Remember)".to_string())
        );
    }

    #[test]
    fn the_owners_set_identity_is_the_identity_remembered() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, None, &[(0, feature_role(None))]);
        let chosen = TmdbIdentity { kind: TmdbKind::Movie, id: 54321 };
        let overrides = Overrides { identity: Some(chosen), ..Overrides::default() };
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &overrides, &Made::default()).unwrap();
        assert_eq!(remembered.tmdb, chosen);
        assert_eq!(remembered.fingerprint, FINGERPRINT);
    }

    #[test]
    fn each_title_keeps_its_own_overrides_for_a_signature_two_titles_share() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[(0, feature_role(Some("Theatrical Cut"))), (1, feature_role(Some("Unrated Cut")))],
        );
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decisions = [decided(&plan, &disc, 0, &record, None), decided(&plan, &disc, 1, &record, None)];
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &decisions, &Overrides::default(), &Made::default()).unwrap();
        assert_eq!(remembered.titles.len(), 2);
        for title in &remembered.titles {
            assert_eq!(title.audio, vec![AudioOverrideEntry {
                signature: sig(StreamKind::Audio, "eng", Family::DtsHdMa, Some(6)),
                action: AudioOverride::Keep { order: Some(0), default: true },
                by: None,
            }]);
            assert_eq!(title.subtitles.len(), 1);
        }
    }

    #[test]
    fn a_decision_that_is_not_a_title_of_the_plan_cannot_be_remembered() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let mut decision = decided(&plan, &disc, 0, &record, None);
        decision.title_key = "t09-00999".to_string();
        assert_eq!(
            remember(FINGERPRINT, &disc, &plan, &[decision], &Overrides::default(), &Made::default()),
            Err("decision t09-00999 is not a title of the plan".to_string())
        );
    }

    #[test]
    fn a_title_without_a_duration_cannot_be_remembered() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(4, feature_role(None))]);
        assert_eq!(
            remember(FINGERPRINT, &disc, &plan, &[], &Overrides::default(), &Made::default()),
            Err("title 4 has no duration (attribute 9) to remember".to_string())
        );
    }

    #[test]
    fn an_unnamed_cut_cannot_be_remembered_until_the_owner_names_it() {
        // Title 1 beside the "Theatrical Cut" is an unnamed cut: stored as Feature, the next job would plan it as a second
        // "Theatrical Cut" on the same path.
        let disc = film_disc();
        let plan =
            plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(Some("Theatrical Cut"))), (1, unnamed_role())]);
        assert_eq!(
            remember(FINGERPRINT, &disc, &plan, &[], &Overrides::default(), &Made::default()),
            Err("planned title 1 (t01-00801) is a cut without an edition name to remember: name it first (spec 8.4)"
                .to_string())
        );
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 0, role: TitleRole::Cut { edition: "Theatrical Cut".to_string() } },
                TitleOverrideEntry { title: 1, role: TitleRole::Cut { edition: "Director's Cut".to_string() } },
            ],
            ..Overrides::default()
        };
        let remembered = remember(FINGERPRINT, &disc, &plan, &[], &overrides, &Made::default()).unwrap();
        assert_eq!(
            remembered.titles.iter().map(|title| title.role.clone()).collect::<Vec<TitleRole>>(),
            vec![
                TitleRole::Cut { edition: "Theatrical Cut".to_string() },
                TitleRole::Cut { edition: "Director's Cut".to_string() },
            ]
        );
    }

    // The final review's fixes (one job's titles on one path, C3 and G3) and the per-title overrides of Remember (F10).

    /// Every title of `numbers` decided under `overrides`, then the job-level `same_path_reviews`.
    fn job_decided(plan: &Plan, disc: &Disc, numbers: &[u32], record: &TmdbRecord, overrides: Option<&Overrides>) -> Vec<FileDecision> {
        let mut decisions: Vec<FileDecision> =
            numbers.iter().map(|&number| decided(plan, disc, number, record, overrides)).collect();
        same_path_reviews(&mut decisions);
        decisions
    }

    /// The owner's Assign titles giving title 0 and title 1 these roles.
    fn assigned(first: TitleRole, second: TitleRole) -> Overrides {
        Overrides {
            titles: vec![TitleOverrideEntry { title: 0, role: first }, TitleOverrideEntry { title: 1, role: second }],
            ..Overrides::default()
        }
    }

    #[test]
    fn two_assigned_features_on_one_path_are_held_with_path_collision() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let overrides = assigned(TitleRole::Feature, TitleRole::Feature);
        let alone = [decided(&plan, &disc, 0, &record, Some(&overrides)), decided(&plan, &disc, 1, &record, Some(&overrides))];
        // Each title alone is filed automatically, and both build the one path of the theatrical cut.
        assert_eq!(path_of(&alone[0]), path_of(&alone[1]));
        assert!(alone.iter().all(|decision| decision.disposition == Disposition::AutoFile && decision.reviews.is_empty()));
        let decisions = job_decided(&plan, &disc, &[0, 1], &record, Some(&overrides));
        for decision in &decisions {
            assert_eq!(decision.reviews, vec![ReviewReason::PathCollision]);
            assert_eq!(decision.disposition, Disposition::NeedsReview);
        }
    }

    #[test]
    fn an_assigned_theatrical_cut_beside_a_feature_is_held_with_path_collision() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let overrides = assigned(TitleRole::Cut { edition: "Theatrical Cut".to_string() }, TitleRole::Feature);
        let decisions = job_decided(&plan, &disc, &[0, 1], &record, Some(&overrides));
        assert_eq!(path_of(&decisions[0]), path_of(&decisions[1]));
        for decision in &decisions {
            assert_eq!(decision.reviews, vec![ReviewReason::PathCollision]);
            assert_eq!(decision.disposition, Disposition::NeedsReview);
        }
    }

    #[test]
    fn two_structural_rivals_approved_without_names_build_one_path_and_are_held_with_path_collision() {
        // 8.3 rule 3's two rivals at 0.60 with multiple_features, approved as they stand: neither has an edition name, so
        // both file to the unnamed path and the job-level step holds them (spec 7: one cut would replace the other).
        let disc = film_disc();
        let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        plan.title_confidence = 0.60;
        plan.reviews = vec![ReviewReason::MultipleFeatures];
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decisions = job_decided(&plan, &disc, &[0, 1], &record, None);
        assert_eq!(path_of(&decisions[0]), path_of(&decisions[1]));
        for decision in &decisions {
            assert_eq!(decision.reviews, vec![ReviewReason::MultipleFeatures, ReviewReason::PathCollision]);
            assert_eq!(decision.disposition, Disposition::NeedsReview);
        }
    }

    #[test]
    fn two_titles_planned_as_one_episode_are_held_with_path_collision() {
        let disc = office_disc();
        let plan = plan_of(
            &disc,
            Kind::Tv,
            Some(OFFICE),
            &[
                (0, episode_role(Some(3), &[15], Some("Example Fifteen"))),
                (1, episode_role(Some(3), &[15], Some("Example Fifteen"))),
            ],
        );
        let record = office_record();
        let decisions = job_decided(&plan, &disc, &[0, 1], &record, None);
        assert_eq!(path_of(&decisions[0]), path_of(&decisions[1]));
        for decision in &decisions {
            assert_eq!(decision.reviews, vec![ReviewReason::PathCollision]);
            assert_eq!(decision.disposition, Disposition::NeedsReview);
        }
    }

    #[test]
    fn two_cuts_with_their_own_edition_names_keep_their_paths_and_file_automatically() {
        let disc = film_disc();
        let plan = plan_of(
            &disc,
            Kind::Movie,
            Some(FILM),
            &[(0, feature_role(Some("Theatrical Cut"))), (1, feature_role(Some("Director's Cut")))],
        );
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let decisions = job_decided(&plan, &disc, &[0, 1], &record, None);
        assert_ne!(path_of(&decisions[0]), path_of(&decisions[1]));
        for decision in &decisions {
            assert!(decision.reviews.is_empty(), "{:?}", decision.reviews);
            assert_eq!(decision.disposition, Disposition::AutoFile);
        }
    }

    #[test]
    fn paths_that_differ_only_by_case_or_separator_are_one_path_and_a_decision_without_a_path_is_left_alone() {
        let disc = film_disc();
        let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, unnamed_role()), (1, unnamed_role())]);
        let record = film_record(12345, "Film", 2010, Some("tt0012345"));
        let mut decisions = [decided(&plan, &disc, 0, &record, None), decided(&plan, &disc, 1, &record, None)];
        let first = decisions[0].path.clone().unwrap();
        decisions[1].path = Some(NamedPath { path: first.path.to_uppercase().replace('\\', "/"), ..first });
        let mut pathless = decided(&plan, &disc, 0, &record, None);
        pathless.path = None;
        pathless.disposition = Disposition::NeedsReview;
        let before = pathless.clone();
        let mut job = vec![decisions[0].clone(), decisions[1].clone(), pathless];
        same_path_reviews(&mut job);
        assert!(job[0].reviews.contains(&ReviewReason::PathCollision));
        assert!(job[1].reviews.contains(&ReviewReason::PathCollision));
        assert_eq!(job[2], before);
    }

    /// An English Dolby Digital stereo track.
    const ENG_AC3_2CH: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "192 Kb/s"), (14, "2")];
    /// An English derived forced-only PGS stream (flags 4096 and 2048).
    const ENG_PGS_FORCED_ONLY: &[(u32, &str)] =
        &[(1, "Subtitles"), (3, "eng"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles"), (22, "6144")];

    /// A Blu-ray of two episode titles 0 and 1 with the same streams.
    fn two_episodes(streams: &[(u32, &[(u32, &str)])]) -> Disc {
        let t0: &[(u32, &str)] = &[(8, "6"), (9, "0:21:37"), (11, "4800000000"), (16, "00001.mpls"), (26, "1")];
        let t1: &[(u32, &str)] = &[(8, "6"), (9, "0:21:30"), (11, "4700000000"), (16, "00002.mpls"), (26, "2")];
        let text = scan_text(&[(1, "Blu-ray disc"), (32, "EXAMPLE SHOW S3D3")], &[(0, t0, streams), (1, t1, streams)]);
        disc(&parse(&text)).unwrap()
    }

    /// The plan of `two_episodes`: title 0 episode 15, title 1 episode 16 of season 3.
    fn two_episode_plan(disc: &Disc) -> Plan {
        plan_of(
            disc,
            Kind::Tv,
            Some(OFFICE),
            &[(0, episode_role(Some(3), &[15], Some("Example Fifteen"))), (1, episode_role(Some(3), &[16], Some("Example Sixteen")))],
        )
    }

    #[test]
    fn a_remembered_job_reproduces_each_titles_reviewed_audio_when_two_titles_disagree() {
        // F10: both episodes hold English DTS-HD MA 5.1 and English Dolby Digital 2.0. In review the owner marks title 0's
        // stereo track as commentary and keeps title 1's, then chooses Remember: each title keeps its own decision.
        let disc = two_episodes(&[(0, HD_VIDEO), (1, ENG_DTS_HD_MA_6CH), (2, ENG_AC3_2CH)]);
        let plan = two_episode_plan(&disc);
        let record = office_record();
        let overrides = Overrides {
            audio: vec![AudioTrackOverride { title: 0, stream: 2, action: AudioOverride::Commentary }],
            ..Overrides::default()
        };
        let reviewed = [decided(&plan, &disc, 0, &record, Some(&overrides)), decided(&plan, &disc, 1, &record, Some(&overrides))];
        assert_eq!(reviewed[0].audio.dropped, vec![(2, AudioDrop::Reviewed)]);
        assert_eq!(reviewed[1].audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), vec![1, 2]);
        let remembered = remember(FINGERPRINT, &disc, &plan, &reviewed, &overrides, &Made::default()).unwrap();
        let dts = sig(StreamKind::Audio, "eng", Family::DtsHdMa, Some(6));
        let stereo = sig(StreamKind::Audio, "eng", Family::Ac3, Some(2));
        assert_eq!(
            remembered.titles[0].audio,
            vec![
                AudioOverrideEntry {
                    signature: dts.clone(),
                    action: AudioOverride::Keep { order: Some(0), default: true },
                    by: None,
                },
                AudioOverrideEntry { signature: stereo.clone(), action: AudioOverride::Commentary, by: None },
            ]
        );
        assert_eq!(
            remembered.titles[1].audio,
            vec![
                AudioOverrideEntry {
                    signature: dts,
                    action: AudioOverride::Keep { order: Some(0), default: true },
                    by: None,
                },
                AudioOverrideEntry {
                    signature: stereo,
                    action: AudioOverride::Keep { order: Some(1), default: false },
                    by: None,
                },
            ]
        );
        // The next job for the fingerprint, without the owner's overrides, decides each title as the owner did, at 1.00.
        let library = LibraryFacts::default();
        let settings = settings();
        let matched = matched_titles(&remembered, &disc);
        for (number, before) in [0, 1].into_iter().zip(&reviewed) {
            let mut next = inputs(&plan, &disc, number, Some(&record), &library, &settings);
            next.audio.remembered = Some(matched[&number].audio.as_slice());
            let again = decide(&next).unwrap();
            let streams = |decision: &FileDecision| decision.audio.kept.iter().map(|track| track.stream).collect::<Vec<u32>>();
            assert_eq!(streams(&again), streams(before), "title {number}");
            assert_eq!(again.audio.confidence, 1.00, "title {number}");
        }
    }

    #[test]
    fn a_remembered_job_reproduces_each_titles_subtitle_role_when_two_titles_disagree() {
        let disc = two_episodes(&[(0, HD_VIDEO), (1, ENG_AC3_6CH), (2, ENG_PGS)]);
        let plan = two_episode_plan(&disc);
        let record = office_record();
        let overrides = Overrides {
            subtitles: vec![SubtitleTrackOverride {
                title: 0,
                stream: 2,
                action: SubtitleOverride::Keep { role: SubtitleRole::Sdh },
            }],
            ..Overrides::default()
        };
        let reviewed = [decided(&plan, &disc, 0, &record, Some(&overrides)), decided(&plan, &disc, 1, &record, Some(&overrides))];
        let roles = |decision: &FileDecision| decision.subtitles.kept.iter().map(|track| track.role).collect::<Vec<_>>();
        assert_eq!(roles(&reviewed[0]), vec![SubtitleRole::Sdh]);
        assert_eq!(roles(&reviewed[1]), vec![SubtitleRole::Regular]);
        let remembered = remember(FINGERPRINT, &disc, &plan, &reviewed, &overrides, &Made::default()).unwrap();
        let pgs = sig(StreamKind::Subtitles, "eng", Family::Pgs, None);
        assert_eq!(
            remembered.titles[0].subtitles,
            vec![SubtitleOverrideEntry {
                signature: pgs.clone(),
                action: SubtitleOverride::Keep { role: SubtitleRole::Sdh },
                by: None,
            }]
        );
        assert_eq!(
            remembered.titles[1].subtitles,
            vec![SubtitleOverrideEntry {
                signature: pgs,
                action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
                by: None,
            }]
        );
        let library = LibraryFacts::default();
        let settings = settings();
        let matched = matched_titles(&remembered, &disc);
        for (number, before) in [0, 1].into_iter().zip(&reviewed) {
            let mut next = inputs(&plan, &disc, number, Some(&record), &library, &settings);
            next.subtitles.remembered = Some(matched[&number].subtitles.as_slice());
            let again = decide(&next).unwrap();
            assert_eq!(roles(&again), roles(before), "title {number}");
            assert_eq!(again.subtitles.confidence, 1.00, "title {number}");
        }
    }

    #[test]
    fn a_forced_only_stream_empty_in_one_title_and_holding_captions_in_the_next_is_remembered_per_title() {
        // Both episodes hold an English PGS stream (2) and its derived forced-only stream (3). In title 0 the forced-only
        // stream is empty and MakeMKV removed it (MSG:4047); in title 1 it holds the forced captions. Flags are not part
        // of the signature, so stream 3 is (subtitles, eng, PGS, position 1) in both titles, each title keeping its own.
        let disc = two_episodes(&[(0, HD_VIDEO), (1, ENG_AC3_6CH), (2, ENG_PGS), (3, ENG_PGS_FORCED_ONLY)]);
        let plan = two_episode_plan(&disc);
        let record = office_record();
        let library = LibraryFacts::default();
        let settings = settings();
        let dialogue: Vec<f64> = (0..1000).map(|k| 10.0 + 6.0 * f64::from(k)).collect();
        let forced: Vec<f64> = (0..20).map(|k| 100.0 + 60.0 * f64::from(k)).collect();
        let mut first = inputs(&plan, &disc, 0, Some(&record), &library, &settings);
        first.subtitles.events = BTreeMap::from([(2, dialogue.clone())]);
        first.subtitles.removed = [3].into_iter().collect();
        let mut second = inputs(&plan, &disc, 1, Some(&record), &library, &settings);
        second.subtitles.events = BTreeMap::from([(2, dialogue.clone()), (3, forced.clone())]);
        let decisions = [decide(&first).unwrap(), decide(&second).unwrap()];
        assert_eq!(decisions[0].subtitles.dropped, vec![(3, SubtitleDrop::DerivedForcedOnlyEmpty)]);
        assert!(decisions[1].subtitles.kept.iter().any(|track| track.stream == 3 && track.role == SubtitleRole::Forced));
        let remembered =
            remember(FINGERPRINT, &disc, &plan, &decisions, &Overrides::default(), &Made::default()).unwrap();
        let regular = SubtitleOverrideEntry {
            signature: sig(StreamKind::Subtitles, "eng", Family::Pgs, None),
            action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
            by: None,
        };
        let forced_only = StreamSignature { position: 1, ..sig(StreamKind::Subtitles, "eng", Family::Pgs, None) };
        assert_eq!(
            remembered.titles[0].subtitles,
            vec![regular.clone(), SubtitleOverrideEntry {
                signature: forced_only.clone(),
                action: SubtitleOverride::Drop,
                by: None,
            }]
        );
        assert!(remembered.titles[1].subtitles.contains(&SubtitleOverrideEntry {
            signature: forced_only,
            action: SubtitleOverride::Keep { role: SubtitleRole::Forced },
            by: None,
        }));
        // The next job for the fingerprint keeps title 1's forced stream as the remembered decision says, at 1.00.
        let matched = matched_titles(&remembered, &disc);
        let mut next = inputs(&plan, &disc, 1, Some(&record), &library, &settings);
        next.subtitles.events = BTreeMap::from([(2, dialogue), (3, forced)]);
        next.subtitles.remembered = Some(matched[&1].subtitles.as_slice());
        let again = decide(&next).unwrap();
        assert!(again.subtitles.kept.iter().any(|track| track.stream == 3 && track.role == SubtitleRole::Forced));
        assert_eq!(again.subtitles.confidence, 1.00);
    }

    /// Who decided what a remembered file holds, and what a later rip takes from it (the what-to-keep design, part 9.1;
    /// plan 3, KP3-R8 to KP3-R14).
    mod who_decided {
        use super::*;
        use std::borrow::Cow;

        use crate::keep::Key;
        use crate::lookup::discdb::DiscDbTitle;
        use crate::subtitle::text;

        const GER_AC3_6CH: &[(u32, &str)] =
            &[(1, "Audio"), (3, "deu"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "640 Kb/s"), (14, "6")];
        const ENG_STEREO: &[(u32, &str)] =
            &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "192 Kb/s"), (14, "2")];
        const ENG_CC: &[(u32, &str)] =
            &[(1, "Subtitles"), (3, "eng"), (5, "S_CC608/DVD"), (6, "CC"), (7, "Closed Captions")];

        /// `ENG_STEREO` with these flags.
        fn flagged(flags: &'static str) -> Vec<(u32, &'static str)> {
            ENG_STEREO.iter().copied().chain([(22, flags)]).collect()
        }

        /// Today's rules as a group, with these changes.
        fn group(changes: &[(Key, &str)]) -> Keep {
            let mut keep = todays_answers();
            for (key, value) in changes {
                keep.set(*key, Some(value)).unwrap();
            }
            keep
        }

        /// A movie of one title, planned as the feature with the key `t00-00800`.
        struct Movie {
            disc: Disc,
            plan: Plan,
            /// The event times of its subtitle streams.
            events: BTreeMap<u32, Vec<f64>>,
            /// The packet MD5 of its sound streams.
            md5: BTreeMap<u32, String>,
            /// What the text rule reads its subtitle streams as; empty when no text was read.
            text: BTreeMap<u32, text::Decision>,
            /// TheDiscDB's record of it.
            discdb: Option<DiscDbTitle>,
        }

        impl Movie {
            /// The movie with these streams after the picture (stream 0), and a TMDb original language.
            fn of(original: &str, streams: &[&[(u32, &str)]]) -> Movie {
                let title: &[(u32, &str)] =
                    &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00800.mpls"), (26, "1,2,3")];
                Movie::on("Blu-ray disc", title, original, &[&[HD_VIDEO], streams].concat())
            }

            /// An English movie on a DVD with an English subtitle track (stream 2) and closed captions of the same
            /// dialogue (stream 3).
            fn with_closed_captions() -> Movie {
                let title: &[(u32, &str)] =
                    &[(8, "20"), (9, "1:38:12"), (11, "6000000000"), (24, "01"), (26, "1")];
                let mut movie = Movie::on("DVD disc", title, "en", &[DVD_VIDEO, ENG_AC3_6CH, ENG_VOBSUB, ENG_CC]);
                movie.events = BTreeMap::from([(2, dialogue()), (3, dialogue())]);
                movie
            }

            /// The movie on a disc of this type, its title with these attributes and streams.
            fn on(disc_type: &str, title: &[(u32, &str)], original: &str, streams: &[&[(u32, &str)]]) -> Movie {
                let streams: Vec<(u32, &[(u32, &str)])> = (0..).zip(streams.iter().copied()).collect();
                let text = scan_text(&[(1, disc_type)], &[(0, title, &streams)]);
                let disc = disc(&parse(&text)).unwrap();
                let mut plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(0, feature_role(None))]);
                plan.wanted = wanted_languages(Some(original));
                let (events, md5, text) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
                Movie { disc, plan, events, md5, text, discdb: None }
            }

            /// An English movie with this many English subtitle tracks from stream 2 on, which all hold one dialogue
            /// with the same number of lines.
            fn of_equal_subtitles(tracks: usize) -> Movie {
                let mut streams = vec![ENG_PGS; tracks + 1];
                streams[0] = ENG_AC3_6CH;
                let mut movie = Movie::of("en", &streams);
                movie.events = (2..).take(tracks).map(|stream| (stream, dialogue())).collect();
                movie
            }

            /// The movie with all its measured subtitle tracks read as this role.
            fn read_as(mut self, role: text::Role) -> Movie {
                let read = text::Decision { role, review: None, note: None };
                self.text = self.events.keys().map(|&stream| (stream, read.clone())).collect();
                self
            }

            /// The decision under `keep`, with what `earlier` gives under these answers, as `lazymkv-dev decide`
            /// applies it, and with this job's answers.
            fn decided(&self, keep: &Keep, earlier: Option<&Remembered>, answers: &Overrides) -> FileDecision {
                let settings = Settings { keep: Some(keep.clone()), ..settings() };
                let now = settings.answers().unwrap();
                let earlier = earlier.map(|earlier| earlier.under(&now, &self.disc, &self.plan.wanted));
                let matched = earlier.as_deref().map(|earlier| matched_titles(earlier, &self.disc)).unwrap_or_default();
                let settles = |earlier: &Remembered| earlier.settles_subtitles(&now, &self.disc, 0);
                let original_language = self.plan.wanted.original_two_letter.clone();
                let record = TmdbRecord { original_language, ..film_record(12345, "Film", 2010, None) };
                let library = LibraryFacts::default();
                let mut input = inputs(&self.plan, &self.disc, 0, Some(&record), &library, &settings);
                input.audio.remembered = matched.get(&0).map(|title| title.audio.as_slice());
                input.audio.md5 = self.md5.clone();
                input.subtitles.remembered = matched.get(&0).map(|title| title.subtitles.as_slice());
                input.subtitles.settled = earlier.as_deref().is_some_and(settles);
                input.subtitles.events = self.events.clone();
                input.subtitles.text = Some(&self.text).filter(|text| !text.is_empty());
                input.subtitles.discdb = self.discdb.as_ref();
                input.overrides = Some(answers);
                decide(&input).unwrap()
            }

            /// The file of `decision`.
            fn stored(&self, decision: &FileDecision, answers: &Overrides, made: &Made<'_>) -> Remembered {
                remember(FINGERPRINT, &self.disc, &self.plan, &[decision.clone()], answers, made).unwrap()
            }

            /// The file of a job under `keep` with these answers and nothing asked or named, and its decision.
            fn first_rip(&self, keep: &Keep, answers: &Overrides) -> (FileDecision, Remembered) {
                let decision = self.decided(keep, None, answers);
                let stored = self.stored(&decision, answers, &made(keep, &[], &[]));
                (decision, stored)
            }

            /// `file` as a job under `keep` reads it.
            fn read<'a>(&self, file: &'a Remembered, keep: &Keep) -> Cow<'a, Remembered> {
                file.under(&keep.answers().unwrap(), &self.disc, &self.plan.wanted)
            }
        }

        /// The times of the 1000 lines of a movie.
        fn dialogue() -> Vec<f64> {
            (0..1000).map(|line| 10.0 + 6.0 * f64::from(line)).collect()
        }

        /// What `remember` reads for a job under `keep` whose reviews asked about and named these IDs.
        fn made<'a>(keep: &'a Keep, asked: &[&str], named: &[(&str, &str)]) -> Made<'a> {
            Made {
                earlier: None,
                keep: Some(keep),
                asked: asked.iter().map(|id| id.to_string()).collect(),
                named: named.iter().map(|(id, word)| (id.to_string(), word.to_string())).collect(),
            }
        }

        /// One answer for a sound track.
        fn sound(stream: u32, action: AudioOverride) -> Overrides {
            Overrides { audio: vec![AudioTrackOverride { title: 0, stream, action }], ..Overrides::default() }
        }

        /// One answer for a subtitle track.
        fn subtitle(stream: u32, action: SubtitleOverride) -> Overrides {
            Overrides { subtitles: vec![SubtitleTrackOverride { title: 0, stream, action }], ..Overrides::default() }
        }

        fn keep_at(order: u32, default: bool) -> AudioOverride {
            AudioOverride::Keep { order: Some(order), default }
        }

        /// The movie's stream with this signature.
        fn stream_of(movie: &Movie, wanted: &StreamSignature) -> u32 {
            let streams = &movie.disc.title(0).unwrap().streams;
            let found = (0..streams.len()).find(|&index| signature(streams, index) == *wanted);
            streams[found.unwrap()].number
        }

        /// What the file holds for the movie's sound tracks, in its order.
        fn sound_of(movie: &Movie, file: &Remembered) -> Vec<(u32, AudioOverride, Option<By>)> {
            let entries = file.titles[0].audio.iter();
            entries.map(|entry| (stream_of(movie, &entry.signature), entry.action.clone(), entry.by)).collect()
        }

        /// The same for its subtitle tracks.
        fn subtitles_of(movie: &Movie, file: &Remembered) -> Vec<(u32, SubtitleOverride, Option<By>)> {
            let entries = file.titles[0].subtitles.iter();
            entries.map(|entry| (stream_of(movie, &entry.signature), entry.action.clone(), entry.by)).collect()
        }

        /// The kept sound tracks in final order: the stream, what it is, and whether it is the default.
        fn kept_sound(decision: &FileDecision) -> Vec<(u32, Option<SoundKind>, bool)> {
            decision.audio.kept.iter().map(|track| (track.stream, track.kind, track.default)).collect()
        }

        fn kept_subtitle_streams(decision: &FileDecision) -> Vec<u32> {
            decision.subtitles.kept.iter().map(|track| track.stream).collect()
        }

        const USER: Option<By> = Some(By::User);
        const RULES: Option<By> = Some(By::Rules);
        const AMBIGUOUS: &[ReviewReason] = &[ReviewReason::SubtitleAmbiguous];

        #[test]
        fn a_file_says_who_decided_each_entry() {
            let movie = Movie::of(
                "en",
                &[ENG_DTS_HD_MA_6CH, ENG_AC3_6CH, ENG_STEREO, SPA_AC3_2CH, ENG_PGS, SPA_PGS],
            );
            let keep = todays_answers();
            let answers = sound(1, keep_at(0, true));
            let decision = movie.decided(&keep, None, &answers);
            // "drop" contradicts the decision, which keeps the track. The word says who decided, not what (KP3-E12).
            let named = [("t00-00800 audio 3", "drop"), ("t00-00800 sub 5", "regular")];
            let file = movie.stored(&decision, &answers, &made(&keep, &["t00-00800 audio 2"], &named));
            assert_eq!(
                sound_of(&movie, &file),
                [
                    (1, keep_at(0, true), USER),
                    (2, keep_at(1, false), USER),
                    (3, keep_at(2, false), USER),
                    (4, AudioOverride::Drop, RULES),
                ]
            );
            let regular = SubtitleOverride::Keep { role: SubtitleRole::Regular };
            assert_eq!(subtitles_of(&movie, &file), [(5, regular, USER), (6, SubtitleOverride::Drop, RULES)]);
            assert_eq!((file.by, &file.keep), (RULES, &Some(keep.clone())));
            let written = serde_json::to_value(&file).unwrap();
            assert_eq!((&written["by"], &written["titles"][0]["audio"][0]["by"]), (&json!("rules"), &json!("user")));
            assert_eq!(serde_json::from_value::<Remembered>(written).unwrap(), file);

            // The list of titles: a title asked about or named, an answer for a title or the season.
            let list_by = |answers: &Overrides, made: &Made<'_>| movie.stored(&decision, answers, made).by;
            let nothing = Overrides::default();
            let titles = vec![TitleOverrideEntry { title: 0, role: TitleRole::Feature }];
            assert_eq!(list_by(&nothing, &made(&keep, &["t00-00800 title"], &[])), USER);
            assert_eq!(list_by(&nothing, &made(&keep, &[], &[("t00-00800 episode", "s1e1")])), USER);
            assert_eq!(list_by(&Overrides { titles, ..Overrides::default() }, &made(&keep, &[], &[])), USER);
            assert_eq!(list_by(&Overrides { season: Some(1), ..Overrides::default() }, &made(&keep, &[], &[])), USER);
            // Or an earlier list of the user's, when the plan took its titles from it. One without a mark stays so
            // (KP3-E13).
            for (by, taken, expected) in [
                (USER, true, USER),
                (None, true, None),
                (RULES, true, RULES),
                (USER, false, RULES),
                (None, false, RULES),
            ] {
                let earlier = Remembered { by, ..file.clone() };
                let mut plan = movie.plan.clone();
                plan.titles[0].remembered = taken;
                let made = Made { earlier: Some(&earlier), ..made(&keep, &[], &[]) };
                let next = remember(FINGERPRINT, &movie.disc, &plan, &[decision.clone()], &nothing, &made).unwrap();
                assert_eq!(next.by, expected, "{by:?} {taken}");
                // The user's own tracks stay the user's.
                assert_eq!(sound_of(&movie, &next), sound_of(&movie, &file));
            }
        }

        #[test]
        fn a_job_from_before_writes_the_file_it_wrote() {
            let disc = film_disc();
            let plan = plan_of(&disc, Kind::Movie, Some(FILM), &[(2, feature_role(None))]);
            let record = film_record(12345, "Film", 2010, Some("tt0012345"));
            let answers = Overrides {
                audio: vec![AudioTrackOverride { title: 2, stream: 1, action: keep_at(0, false) }],
                ..Overrides::default()
            };
            let decision = decided(&plan, &disc, 2, &record, Some(&answers));
            // What the reviews of such a job recorded, had they recorded anything, is not in the file either.
            let group = todays_answers();
            let made = Made { keep: None, ..made(&group, &["t00-00802 title"], &[("t00-00802 sub 3", "regular")]) };
            let file = remember(FINGERPRINT, &disc, &plan, &[decision], &answers, &made).unwrap();
            let expected = r#"{
  "fingerprint": "5b0f8a3c9d2e4f6071829a3b4c5d6e7f",
  "tmdb": {
    "kind": "movie",
    "id": 12345
  },
  "titles": [
    {
      "source_file": "00802.mpls",
      "dvd_title": null,
      "segment_map": "5",
      "seconds": 6000,
      "role": {
        "role": "feature"
      },
      "streams": [
        {
          "kind": "audio",
          "language": "eng",
          "codec": "ac3",
          "channels": 6,
          "position": 0
        },
        {
          "kind": "audio",
          "language": "spa",
          "codec": "ac3",
          "channels": 2,
          "position": 0
        },
        {
          "kind": "subtitles",
          "language": "eng",
          "codec": "pgs",
          "channels": null,
          "position": 0
        },
        {
          "kind": "subtitles",
          "language": "spa",
          "codec": "pgs",
          "channels": null,
          "position": 0
        }
      ],
      "audio": [
        {
          "signature": {
            "kind": "audio",
            "language": "eng",
            "codec": "ac3",
            "channels": 6,
            "position": 0
          },
          "action": "keep",
          "order": 0,
          "default": true
        },
        {
          "signature": {
            "kind": "audio",
            "language": "spa",
            "codec": "ac3",
            "channels": 2,
            "position": 0
          },
          "action": "drop"
        }
      ],
      "subtitles": [
        {
          "signature": {
            "kind": "subtitles",
            "language": "eng",
            "codec": "pgs",
            "channels": null,
            "position": 0
          },
          "action": "keep",
          "role": "regular"
        },
        {
          "signature": {
            "kind": "subtitles",
            "language": "spa",
            "codec": "pgs",
            "channels": null,
            "position": 0
          },
          "action": "drop"
        }
      ]
    }
  ]
}"#;
            assert_eq!(serde_json::to_string_pretty(&file).unwrap(), expected);
        }

        #[test]
        fn a_changed_answer_leaves_only_the_user_s_own_entries() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, ENG_STEREO, SPA_AC3_2CH, ENG_PGS]);
            let today = todays_answers();
            let (_, file) = movie.first_rip(&today, &sound(2, AudioOverride::Drop));
            let same = movie.read(&file, &today);
            assert!(matches!(same, Cow::Borrowed(whole) if *whole == file));
            assert!(file.titles_apply(&today.answers().unwrap()));

            let changed = group(&[(Key::Commentaries, "keep")]);
            let left = movie.read(&file, &changed).into_owned();
            assert_eq!(sound_of(&movie, &left), [(2, AudioOverride::Drop, USER)]);
            assert!(left.titles[0].subtitles.is_empty());
            // The match with the title and its streams is the same.
            assert_eq!(track_answers(&left, &movie.disc, 0), TrackAnswers::Given(&left.titles[0]));
            assert_eq!(left.titles[0].streams, file.titles[0].streams);
            assert_eq!(kept_sound(&movie.decided(&changed, Some(&file), &Overrides::default())), [(1, None, true)]);

            assert_eq!(file.by, RULES);
            assert!(!file.titles_apply(&changed.answers().unwrap()));
            assert!(Remembered { by: USER, ..file.clone() }.titles_apply(&changed.answers().unwrap()));
            // A job from before the questions reads every file whole.
            let before = Answers::before_choices(&Settings::default());
            assert!(matches!(file.under(&before, &movie.disc, &movie.plan.wanted), Cow::Borrowed(_)));
            assert!(file.titles_apply(&before));
        }

        #[test]
        fn a_kept_commentary_is_one_again_in_the_next_rip() {
            let commentary = flagged("1");
            let movie = Movie::of("fr", &[ENG_AC3_6CH, commentary.as_slice(), ENG_PGS]);
            let keep = group(&[(Key::Commentaries, "keep")]);
            let answers = subtitle(3, SubtitleOverride::Drop);
            let (first, file) = movie.first_rip(&keep, &answers);
            assert!(first.reviews.contains(&ReviewReason::OriginalLanguageMissing), "{:?}", first.reviews);
            assert_eq!(kept_sound(&first), [(1, None, true), (2, Some(SoundKind::Commentary), false)]);
            assert_eq!(sound_of(&movie, &file), [(1, keep_at(0, true), RULES)]);
            let again = movie.decided(&keep, Some(&file), &Overrides::default());
            assert_eq!(again.audio.kept, first.audio.kept);
            assert_eq!(again.audio.kept[1].name, "Commentary (Dolby Digital 2.0)");
            // The user named it.
            let named = movie.stored(&first, &answers, &made(&keep, &[], &[("t00-00800 audio 2", "keep")]));
            assert_eq!(sound_of(&movie, &named)[1], (2, AudioOverride::Commentary, USER));
            assert_eq!(movie.decided(&keep, Some(&named), &Overrides::default()).audio.kept, first.audio.kept);

            // Sound for blind viewers has no word of its own, so the marks alone say what it is.
            let described = flagged("4");
            let movie = Movie::of("en", &[ENG_AC3_6CH, described.as_slice()]);
            let keep = group(&[(Key::SoundForBlind, "keep")]);
            let first = movie.decided(&keep, None, &Overrides::default());
            assert_eq!(kept_sound(&first)[1], (2, Some(SoundKind::AudioDescription), false));
            let named = made(&keep, &[], &[("t00-00800 audio 2", "keep")]);
            let file = movie.stored(&first, &Overrides::default(), &named);
            assert_eq!(sound_of(&movie, &file), [(1, keep_at(0, true), RULES)]);
        }

        #[test]
        fn a_track_kept_by_hand_does_not_move_a_new_language() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, ENG_STEREO, GER_AC3_6CH]);
            let today = todays_answers();
            let german = group(&[(Key::SoundLanguages, "deu,eng"), (Key::FirstLanguage, "deu")]);
            let nothing = Overrides::default();
            let first = movie.decided(&today, None, &nothing);
            // The word as an answer, and as one that only confirms what stands.
            for (word, default) in [("keep", false), ("default", true)] {
                let answers = sound(1, keep_at(0, default));
                let answered = movie.stored(&movie.decided(&today, None, &answers), &answers, &made(&today, &[], &[]));
                let confirmed = movie.stored(&first, &nothing, &made(&today, &[], &[("t00-00800 audio 1", word)]));
                for file in [answered, confirmed] {
                    assert_eq!(sound_of(&movie, &file)[0], (1, keep_at(0, default), USER), "{word}");
                    // Read whole, the English track is the default again: it is the first one.
                    let whole = movie.decided(&today, Some(&file), &nothing);
                    assert_eq!(kept_sound(&whole), [(1, None, true), (2, None, false)], "{word}");
                    let again = movie.decided(&german, Some(&file), &nothing);
                    let expected = [(3, None, !default), (1, None, default), (2, None, false)];
                    assert_eq!(kept_sound(&again), expected, "{word}");
                    // The new file says the same of the user's word.
                    let made = Made { earlier: Some(&file), ..made(&german, &[], &[]) };
                    let next = movie.stored(&again, &nothing, &made);
                    let expected = [(3, keep_at(0, !default), RULES), (1, keep_at(1, default), USER)];
                    assert_eq!(sound_of(&movie, &next)[..2], expected, "{word}");
                }
            }
        }

        #[test]
        fn the_word_commentary_outlives_a_kept_track() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, ENG_STEREO]);
            let keep = group(&[(Key::Commentaries, "keep")]);
            let (first, file) = movie.first_rip(&keep, &sound(2, AudioOverride::Commentary));
            assert_eq!(kept_sound(&first), [(1, None, true), (2, Some(SoundKind::Commentary), false)]);
            assert_eq!(sound_of(&movie, &file)[1], (2, AudioOverride::Commentary, USER));
            let leave_out = group(&[(Key::Commentaries, "leave_out")]);
            let again = movie.decided(&leave_out, Some(&file), &Overrides::default());
            assert_eq!(again.audio.dropped, [(2, AudioDrop::SaidCommentary)]);
            // The word stays the user's through a rip that leaves the track out.
            let made = Made { earlier: Some(&file), ..made(&leave_out, &[], &[]) };
            let next = movie.stored(&again, &Overrides::default(), &made);
            assert_eq!(sound_of(&movie, &next)[1], (2, AudioOverride::Commentary, USER));
            assert_eq!(kept_sound(&movie.decided(&keep, Some(&next), &Overrides::default())), kept_sound(&first));
        }

        #[test]
        fn a_rules_drop_does_not_outlive_a_correction() {
            let mut movie = Movie::of("en", &[ENG_AC3_6CH, ENG_PGS, ENG_PGS]);
            // One dialogue, with 200 more events in the track for the deaf (stream 3).
            let dialogue: Vec<f64> = (0..1000).map(|line| 10.0 + 6.0 * f64::from(line)).collect();
            let mut for_the_deaf = dialogue.clone();
            for_the_deaf.extend((0..200).map(|sound| 13.0 + 30.0 * f64::from(sound)));
            for_the_deaf.sort_by(f64::total_cmp);
            movie.events = BTreeMap::from([(2, dialogue), (3, for_the_deaf)]);
            let ordinary = group(&[(Key::SubtitlesForDeaf, "ordinary")]);
            let (first, file) = movie.first_rip(&ordinary, &Overrides::default());
            assert_eq!(kept_subtitle_streams(&first), [2]);
            assert_eq!(first.subtitles.dropped, [(3, SubtitleDrop::NotThatKind)]);
            let regular = SubtitleOverride::Keep { role: SubtitleRole::Regular };
            assert_eq!(subtitles_of(&movie, &file), [(2, regular.clone(), RULES)]);
            // The next rip under the same answers: the ordinary track turns out to be a commentary.
            let correction = subtitle(2, SubtitleOverride::Commentary);
            assert_eq!(kept_subtitle_streams(&movie.decided(&ordinary, Some(&file), &correction)), [3]);
            // The user's own "drop" stays.
            let (_, file) = movie.first_rip(&ordinary, &subtitle(3, SubtitleOverride::Drop));
            assert_eq!(subtitles_of(&movie, &file), [(2, regular, RULES), (3, SubtitleOverride::Drop, USER)]);
            assert!(movie.decided(&ordinary, Some(&file), &correction).subtitles.kept.is_empty());
        }

        /// KP3-E14: the other track is left out for its kind and has no entry, which keeps no doubt open, also not the
        /// one that the text casts on that track alone.
        #[test]
        fn an_approved_subtitle_track_is_not_asked_about_again() {
            let nothing = Overrides::default();
            let cases = [(2, "ordinary", 2), (2, "for_deaf", 3), (3, "ordinary", 2), (3, "for_deaf", 3)];
            let readings = [None, Some(text::Role::Regular), Some(text::Role::Sdh)];
            for ((tracks, kind, kept), read) in cases.into_iter().flat_map(|case| readings.map(|read| (case, read))) {
                let movie = Movie::of_equal_subtitles(tracks);
                let movie = match read {
                    Some(role) => movie.read_as(role),
                    None => movie,
                };
                let keep = group(&[(Key::SubtitlesForDeaf, kind)]);
                let first = movie.decided(&keep, None, &nothing);
                assert_eq!(first.reviews, [ReviewReason::SubtitleAmbiguous], "{tracks} {kind} {read:?}");
                assert_eq!((kept_subtitle_streams(&first), &first.subtitles.in_doubt), (vec![kept], &vec![kept]));
                let asked = format!("t00-00800 sub {kept}");
                let file = movie.stored(&first, &nothing, &made(&keep, &[&asked], &[]));
                let other_sound = group(&[(Key::SubtitlesForDeaf, kind), (Key::Commentaries, "keep")]);
                for now in [&keep, &other_sound] {
                    let next = movie.decided(now, Some(&file), &nothing);
                    assert!(next.reviews.is_empty(), "{tracks} {kind} {read:?}: {:?}", next.reviews);
                    assert_eq!(kept_subtitle_streams(&next), [kept], "{tracks} {kind} {read:?}");
                    assert_eq!(next.subtitles.case, SubtitleCase::Alignment, "{tracks} {kind} {read:?}");
                }
            }
        }

        /// KP3-E21: the text's word on a track that is left out is the only doubt. The kept track of the group is asked
        /// about, so that the approval is the user's and lasts through a changed answer.
        #[test]
        fn a_doubt_of_the_text_alone_is_asked_about_once() {
            let mut movie = Movie::of_equal_subtitles(2);
            // Stream 3 is the one for the deaf by its number of lines, and an ordinary one by its text.
            let sounds = (0..200).map(|sound| 13.0 + 30.0 * f64::from(sound));
            movie.events.get_mut(&3).unwrap().extend(sounds);
            let movie = movie.read_as(text::Role::Regular);
            let (keep, nothing) = (group(&[(Key::SubtitlesForDeaf, "ordinary")]), Overrides::default());
            let first = movie.decided(&keep, None, &nothing);
            assert_eq!(first.reviews, [ReviewReason::SubtitleAmbiguous]);
            assert_eq!((kept_subtitle_streams(&first), &first.subtitles.in_doubt), (vec![2], &vec![2]));
            // Approved as it stands.
            let file = movie.stored(&first, &nothing, &made(&keep, &["t00-00800 sub 2"], &[]));
            let regular = SubtitleOverride::Keep { role: SubtitleRole::Regular };
            assert_eq!(subtitles_of(&movie, &file), [(2, regular, USER)]);
            let other_sound = group(&[(Key::SubtitlesForDeaf, "ordinary"), (Key::Commentaries, "keep")]);
            for now in [&keep, &other_sound] {
                let next = movie.decided(now, Some(&file), &nothing);
                assert_eq!((kept_subtitle_streams(&next), next.reviews), (vec![2], vec![]));
            }
        }

        /// `movie` is held for its subtitles alone under `keep`, keeps these and is approved as it stands. The next two
        /// rips under the same answers are not held, the second one after an approval about something else. The file
        /// of the first job.
        fn approved_once(movie: &Movie, keep: &Keep, kept: &[u32]) -> Remembered {
            let nothing = Overrides::default();
            let first = movie.decided(keep, None, &nothing);
            assert_eq!((kept_subtitle_streams(&first).as_slice(), &first.reviews[..]), (kept, AMBIGUOUS));
            let asked = first.subtitles.in_doubt.iter().map(|stream| format!("{} sub {stream}", first.title_key));
            let approved = Made { asked: asked.collect(), ..made(keep, &[], &[]) };
            let file = movie.stored(&first, &nothing, &approved);
            let mut latest = file.clone();
            for rip in [2, 3] {
                let next = movie.decided(keep, Some(&latest), &nothing);
                assert!(next.reviews.is_empty(), "rip {rip}: {:?}", next.reviews);
                assert_eq!(kept_subtitle_streams(&next), kept, "rip {rip}");
                assert_eq!((next.subtitles.confidence, next.subtitles.in_doubt.len()), (1.0, 0), "rip {rip}");
                let approved = Made { earlier: Some(&latest), ..made(keep, &[], &[]) };
                latest = movie.stored(&next, &nothing, &approved);
            }
            file
        }

        /// KP3-E23: the closed captions are kept and are no track of the dialogue group, so no entry of the file is
        /// about the doubt that the text casts on the other track.
        #[test]
        fn closed_captions_are_asked_about_once() {
            let movie = Movie::with_closed_captions().read_as(text::Role::Sdh);
            let keep = group(&[(Key::SubtitlesForDeaf, "for_deaf")]);
            let file = approved_once(&movie, &keep, &[3]);
            // Another answer about subtitles: the doubt is judged again, and the track in doubt is a kept one now.
            let ordinary = group(&[(Key::SubtitlesForDeaf, "ordinary")]);
            let changed = movie.decided(&ordinary, Some(&file), &Overrides::default());
            assert_eq!((kept_subtitle_streams(&changed), &changed.reviews[..]), (vec![2], AMBIGUOUS));
            assert_eq!(changed.subtitles.in_doubt, [2]);
            // The closed captions turn out to be a commentary. The other track comes back, whichever kind it is.
            let correction = subtitle(3, SubtitleOverride::Commentary);
            let corrected = movie.decided(&keep, Some(&file), &correction);
            assert_eq!((kept_subtitle_streams(&corrected), corrected.reviews), (vec![2], vec![]));
            // The rules from before the choices ask as they did.
            assert!(file.settles_subtitles(&keep.answers().unwrap(), &movie.disc, 0));
            let before = Answers::before_choices(&Settings::default());
            assert!(!file.settles_subtitles(&before, &movie.disc, 0));
        }

        /// KP3-E23: TheDiscDB describes stream 2 as the track for the deaf, and the text reads it as an ordinary one.
        /// Stream 3 is in between by its timing, so it is kept and is no track of the dialogue group.
        #[test]
        fn a_described_track_is_asked_about_once() {
            let mut movie = Movie::of("en", &[ENG_AC3_6CH, ENG_PGS, ENG_PGS]);
            let other = (0..600).map(|line| 3012.5 + 6.0 * f64::from(line));
            let in_between = dialogue().into_iter().take(500).chain(other).collect();
            movie.events = BTreeMap::from([(2, dialogue()), (3, in_between)]);
            let pgs = |index: u32, description: Option<&str>| {
                json!({"index": index, "type": "Subtitles", "name": "HDMV PGS Subtitles", "language_code": "eng",
                       "language": "English", "description": description})
            };
            let tracks = json!([
                {"index": 0, "type": "Video", "name": "Mpeg4 AVC High@L4.1"},
                {"index": 1, "type": "Audio", "name": "Dolby Digital", "audio_type": "Surround 5.1",
                 "language_code": "eng", "language": "English"},
                pgs(2, Some("English SDH")),
                pgs(3, None)
            ]);
            movie.discdb = Some(serde_json::from_value(json!({"index": 0, "tracks": tracks})).unwrap());
            let movie = movie.read_as(text::Role::Regular);
            let keep = group(&[(Key::SubtitlesForDeaf, "ordinary")]);
            let file = approved_once(&movie, &keep, &[3]);
            let for_deaf = group(&[(Key::SubtitlesForDeaf, "for_deaf")]);
            let changed = movie.decided(&for_deaf, Some(&file), &Overrides::default());
            assert_eq!((kept_subtitle_streams(&changed), &changed.reviews[..]), (vec![3, 2], AMBIGUOUS));
            assert_eq!(changed.subtitles.in_doubt, [2]);
            // Stream 3 turns out to be a commentary. The other track comes back with its doubt.
            let correction = subtitle(3, SubtitleOverride::Commentary);
            let corrected = movie.decided(&keep, Some(&file), &correction);
            assert_eq!((kept_subtitle_streams(&corrected), &corrected.reviews[..]), (vec![2], AMBIGUOUS));
            assert_eq!(corrected.subtitles.in_doubt, [2]);
        }

        /// A title that the job of the file did not want has no entry in it, and nobody approved its tracks.
        #[test]
        fn a_title_that_was_not_filed_is_asked_about() {
            let movie = Movie::of_equal_subtitles(2);
            let (keep, nothing) = (group(&[(Key::SubtitlesForDeaf, "ordinary")]), Overrides::default());
            let mut file = approved_once(&movie, &keep, &[2]);
            let title = &mut file.titles[0];
            title.role = TitleRole::Ignored;
            (title.audio, title.subtitles) = (Vec::new(), Vec::new());
            let wanted_now = movie.decided(&keep, Some(&file), &nothing);
            assert_eq!((&wanted_now.reviews[..], wanted_now.subtitles.in_doubt), (AMBIGUOUS, vec![2]));
        }

        /// A file from before the questions has an entry for every track its job knew, and one from before the lists of
        /// streams cannot say that another track is new. Nobody approved that one.
        #[test]
        fn a_track_that_a_file_from_before_does_not_know_is_asked_about() {
            // One track too many, and the answers keep two of the three.
            let movie = Movie::of_equal_subtitles(3);
            let (today, nothing) = (todays_answers(), Overrides::default());
            let first = movie.decided(&today, None, &nothing);
            assert_eq!((kept_subtitle_streams(&first), &first.reviews[..]), (vec![2, 3], AMBIGUOUS));
            let mut file = movie.stored(&first, &nothing, &Made { keep: None, ..made(&today, &[], &[]) });
            file.titles[0].streams = None;
            assert_eq!(subtitles_of(&movie, &file).len(), 3);
            let again = movie.decided(&today, Some(&file), &nothing);
            assert!(again.reviews.is_empty(), "{:?}", again.reviews);
            file.titles[0].subtitles.retain(|entry| stream_of(&movie, &entry.signature) != 3);
            let later = movie.decided(&today, Some(&file), &nothing);
            assert_eq!(kept_subtitle_streams(&later), [2, 3]);
            assert_eq!((&later.reviews[..], later.subtitles.in_doubt), (AMBIGUOUS, vec![3]));
        }

        #[test]
        fn a_doubt_stays_open_for_a_kept_track_that_nobody_decided_on() {
            // One track too many, and the answers keep two of the three.
            let movie = Movie::of_equal_subtitles(3);
            let regular = SubtitleOverride::Keep { role: SubtitleRole::Regular };
            let one = movie.decided(&todays_answers(), None, &subtitle(2, regular));
            assert_eq!(kept_subtitle_streams(&one), [2, 3]);
            assert_eq!((one.reviews, one.subtitles.in_doubt), (vec![ReviewReason::SubtitleAmbiguous], vec![3]));
        }

        /// KP3-E15: the rules write the default at the first place alone, so the file says that the user chose it.
        #[test]
        fn a_default_chosen_by_hand_before_the_choices_lasts() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, GER_AC3_6CH]);
            let (today, nothing) = (todays_answers(), Overrides::default());
            let answers = sound(2, keep_at(1, true));
            let first = movie.decided(&today, None, &answers);
            let before = Made { keep: None, ..made(&today, &[], &[]) };
            let old = movie.stored(&first, &answers, &before);
            assert_eq!(sound_of(&movie, &old), [(1, keep_at(0, false), None), (2, keep_at(1, true), None)]);
            let german_first = [(1, None, false), (2, None, true)];
            let changed = group(&[(Key::Commentaries, "keep")]);
            assert_eq!(kept_sound(&movie.decided(&changed, Some(&old), &nothing)), german_first);
            // Two rips under the same answers, each approved without a word of its own.
            let mut file = old;
            for _ in 0..2 {
                let again = movie.decided(&today, Some(&file), &nothing);
                assert_eq!(kept_sound(&again), german_first);
                let approved = Made { earlier: Some(&file), ..made(&today, &["t00-00800 audio 2"], &[]) };
                let next = movie.stored(&again, &nothing, &approved);
                assert_eq!(sound_of(&movie, &next), [(1, keep_at(0, false), RULES), (2, keep_at(1, true), USER)]);
                file = next;
            }
            assert_eq!(kept_sound(&movie.decided(&today, Some(&file), &nothing)), german_first);
        }

        /// KP3-E16: the same answers decide again on a track that is not the first of its language.
        #[test]
        fn a_second_track_comes_back_when_the_first_is_a_commentary() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, ENG_STEREO]);
            let keep = group(&[(Key::SoundTracks, "first")]);
            let nothing = Overrides::default();
            let first = movie.decided(&keep, None, &nothing);
            assert_eq!(first.audio.dropped, [(2, AudioDrop::NotFirst)]);
            let file = movie.stored(&first, &nothing, &made(&keep, &["t00-00800 audio 1"], &[]));
            assert_eq!(sound_of(&movie, &file), [(1, keep_at(0, false), USER)]);
            let next = movie.decided(&keep, Some(&file), &nothing);
            assert_eq!((&next.audio.dropped, next.audio.confidence), (&first.audio.dropped, 0.95));
            assert!(next.reviews.is_empty(), "{:?}", next.reviews);
            let corrected = movie.decided(&keep, Some(&file), &sound(1, AudioOverride::Commentary));
            assert_eq!(kept_sound(&corrected), [(2, None, true)]);
            // The user's own "drop" stays.
            let named = movie.stored(&first, &nothing, &made(&keep, &[], &[("t00-00800 audio 2", "drop")]));
            assert_eq!(sound_of(&movie, &named)[1], (2, AudioOverride::Drop, USER));
        }

        /// The same for a second copy of a track (D13).
        #[test]
        fn a_second_copy_comes_back_when_the_first_is_a_commentary() {
            let mut movie = Movie::of("en", &[ENG_AC3_6CH, ENG_AC3_6CH]);
            movie.md5 = [1, 2].map(|stream| (stream, "0f343b0931126a20f133d67c2b018a3b".to_string())).into();
            let (keep, nothing) = (todays_answers(), Overrides::default());
            let (first, file) = movie.first_rip(&keep, &nothing);
            assert_eq!(first.audio.dropped, [(2, AudioDrop::Duplicate { of: 1 })]);
            assert_eq!(sound_of(&movie, &file), [(1, keep_at(0, true), RULES)]);
            let corrected = movie.decided(&keep, Some(&file), &sound(1, AudioOverride::Commentary));
            assert_eq!(kept_sound(&corrected), [(2, None, true)]);
            // A job from before the questions writes the entry it wrote.
            let before = movie.stored(&first, &nothing, &Made { keep: None, ..made(&keep, &[], &[]) });
            assert_eq!(sound_of(&movie, &before), [(1, keep_at(0, true), None), (2, AudioOverride::Drop, None)]);
        }

        #[test]
        fn a_decision_says_who_made_the_remembered_one() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, ENG_STEREO, SPA_AC3_2CH, ENG_PGS, SPA_PGS]);
            let (keep, nothing) = (todays_answers(), Overrides::default());
            let (first, file) = movie.first_rip(&keep, &sound(2, AudioOverride::Drop));
            let marks = |decision: &FileDecision| {
                let written = serde_json::to_value(decision).unwrap();
                let part = |name: &str| written[name].get("remembered_by").cloned();
                (part("audio"), part("subtitles"))
            };
            assert_eq!(marks(&first), (None, None));
            let next = movie.decided(&keep, Some(&file), &nothing);
            let by_the_rules = Some(json!([[4, "rules"], [5, "rules"]]));
            assert_eq!(marks(&next), (Some(json!([[1, "rules"], [2, "user"], [3, "rules"]])), by_the_rules.clone()));
            // An answer of this job takes the place of the file's entry.
            let answered = movie.decided(&keep, Some(&file), &sound(3, AudioOverride::Drop));
            assert_eq!(marks(&answered), (Some(json!([[1, "rules"], [2, "user"]])), by_the_rules));
            // An entry without a mark has none here, and the rules from before the choices write none.
            let mut unmarked = file.clone();
            unmarked.titles[0].audio.iter_mut().for_each(|entry| entry.by = None);
            unmarked.titles[0].subtitles.iter_mut().for_each(|entry| entry.by = None);
            assert_eq!(marks(&movie.decided(&keep, Some(&unmarked), &nothing)), (None, None));
            let settings = settings();
            let library = LibraryFacts::default();
            let mut input = inputs(&movie.plan, &movie.disc, 0, None, &library, &settings);
            input.audio.remembered = Some(&file.titles[0].audio);
            input.subtitles.remembered = Some(&file.titles[0].subtitles);
            let before = decide(&input).unwrap();
            assert!(before.audio.dropped.contains(&(2, AudioDrop::Remembered)));
            assert_eq!(marks(&before), (None, None));
        }

        /// KP3-E17: the word "default" of this job counts before the file's, whoever wrote that one.
        #[test]
        fn a_default_answered_now_counts_before_the_file_s() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, GER_AC3_6CH]);
            let (keep, nothing) = (group(&[(Key::SoundLanguages, "eng,deu")]), Overrides::default());
            let first = movie.decided(&keep, None, &nothing);
            let german = sound(2, keep_at(1, true));
            let german_first = [(1, None, false), (2, None, true)];
            for (named, by) in [(&[][..], RULES), (&[("t00-00800 audio 1", "default")][..], USER)] {
                let file = movie.stored(&first, &nothing, &made(&keep, &[], named));
                assert_eq!(sound_of(&movie, &file), [(1, keep_at(0, true), by), (2, keep_at(1, false), RULES)]);
                let next = movie.decided(&keep, Some(&file), &german);
                assert_eq!(kept_sound(&next), german_first, "{by:?}");
                let made = Made { earlier: Some(&file), ..made(&keep, &[], &[]) };
                let file = movie.stored(&next, &german, &made);
                assert_eq!(sound_of(&movie, &file), [(1, keep_at(0, false), by), (2, keep_at(1, true), USER)]);
                assert_eq!(kept_sound(&movie.decided(&keep, Some(&file), &nothing)), german_first, "{by:?}");
            }
            // Of two answers of one job the first in the final order counts.
            let audio = [sound(1, keep_at(0, true)).audio, german.audio.clone()].concat();
            let both = Overrides { audio, ..nothing };
            assert_eq!(kept_sound(&movie.decided(&keep, None, &both)), [(1, None, true), (2, None, false)]);
        }

        /// The rules from before the choices take the first one in the final order, wherever it comes from.
        #[test]
        fn before_the_choices_the_first_default_counts() {
            let movie = Movie::of("en", &[ENG_AC3_6CH, GER_AC3_6CH]);
            let keep = group(&[(Key::SoundLanguages, "eng,deu")]);
            let (_, file) = movie.first_rip(&keep, &Overrides::default());
            let (settings, library) = (settings(), LibraryFacts::default());
            assert!(settings.answers().unwrap().before_choices);
            let german = sound(2, keep_at(1, true));
            let mut input = inputs(&movie.plan, &movie.disc, 0, None, &library, &settings);
            input.overrides = Some(&german);
            assert_eq!(kept_sound(&decide(&input).unwrap()), [(1, None, false), (2, None, true)]);
            input.audio.remembered = Some(&file.titles[0].audio);
            assert_eq!(kept_sound(&decide(&input).unwrap()), [(1, None, true), (2, None, false)]);
        }
    }
}
