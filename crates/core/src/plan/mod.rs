//! The disc phase's planning (spec 6.1 step 5): the disc kind and its groups (8.2, `kind`), the movie titles and
//! their editions (8.3 rules 1 to 4 and 8.4, `movie`), the TV titles and season sessions (8.5, `tv`), the mode the
//! title confidence sets (6.2, 6.3, 8.8, `Mode`), and the planner itself, `plan`: it runs those rules and the
//! identification (8.1) in 6.1 step 5's order, applies remembered decisions and the owner's review decisions (spec 5,
//! 11; each sets the confidence it covers to 1.00, 8.8), orders and keys the titles (spec 5's title key), fixes the
//! identity and title confidences and gathers the review reasons and notes. `staging_bytes_needed` and
//! `write_bytes_needed` are section 7's space checks. Used by the decision (Task 13) and by `lazymkv-dev plan` and
//! `decide` (Tasks 15 and 16).

pub mod extras;
pub mod guards;
pub mod kind;
pub mod movie;
pub mod season;
pub mod tv;

pub use crate::lookup::Kind;
pub use kind::{Group, KindSource};

use std::collections::{BTreeMap, BTreeSet};

use crate::disc::{Disc, Title};
use crate::keep::{own_language, Answers, Key, Languages};
use crate::lang::{wanted_languages, Wanted};
use crate::lookup::discdb::{match_titles, DiscDbRecord};
use crate::lookup::name::DiscName;
use crate::lookup::tmdb::{TmdbIdentity, TmdbKind, TmdbRecord};
use crate::lookup::{
    discdb_entry_is_of, discdb_identity, identify, kind_match, record_to_fetch, Identity, IdentityStep, KindMatch,
    LookupInputs, RuntimeFacts, REMEMBERED_CONFIDENCE,
};
pub use crate::lookup::{KindMatchRecord, KIND_LOOKUP_PENDING};
use crate::plan::extras::{ExtraKind, Settled};
use crate::plan::movie::{is_theatrical, Feature, LibraryFacts, MoviePlan, StructureOutcome, TitleRule};
use crate::plan::tv::{Episode, EpisodeTitle, Found, SeasonSession, TvPlan};
use crate::remembered::{Overrides, Remembered, TitleRole};
use crate::review::{sorted_unique, Note, Noted, ReviewReason};
use crate::settings::Settings;

/// 6.2 or 6.3: Direct rips the planned titles; Copy backs up the whole disc and decides after review. Spec 6.2, 6.3, 8.8.
/// Def: T5. Use: T7, T14, T15.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Direct,
    Copy,
}

impl Mode {
    /// Both modes, Direct first.
    pub const ALL: [Mode; 2] = [Mode::Direct, Mode::Copy];

    /// The serde spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Direct => "direct",
            Mode::Copy => "copy",
        }
    }
}

impl std::str::FromStr for Mode {
    type Err = String;

    /// Only the `as_str` spellings.
    fn from_str(text: &str) -> Result<Mode, String> {
        Mode::ALL.into_iter().find(|mode| mode.as_str() == text).ok_or_else(|| format!("'{text}' is not a mode"))
    }
}

/// The mode rule of design part 8.1 (spec 6.2, 6.3, 8.8; ruling T34-R1). At or above `settings.auto_threshold`: Direct.
/// Below it: a TV plan with at least one title is Direct; a film with 1 to `settings.direct_candidates_max` candidate
/// titles is Direct; any other plan is Copy. `candidates` is a film's candidate set (its features and the titles still
/// in the running in each group rule 3.4 could not pick) or a TV plan's titles. Reads `settings.auto_threshold` and
/// `settings.direct_candidates_max` only. Def: T5, phase 3 pull request 4. Use: T7.
pub fn mode(kind: Kind, title_confidence: f64, candidates: usize, settings: &Settings) -> Mode {
    if title_confidence >= settings.auto_threshold {
        return Mode::Direct;
    }
    let direct = match kind {
        Kind::Tv => candidates >= 1,
        Kind::Movie => candidates >= 1 && candidates as u64 <= u64::from(settings.direct_candidates_max),
    };
    if direct {
        Mode::Direct
    } else {
        Mode::Copy
    }
}

/// Spec 5: `t<NN>-<source file stem>` ("t00-00800") or `t<NN>-title<attribute 24>` on a DVD ("t00-title01"); `order` is the
/// title's position in `Plan.titles`. `NN` is `order` written with at least two digits; attribute 24 keeps MakeMKV's
/// spelling ("01", Open point 18), so keys stay stable across scans of the same disc. A Blu-ray title without attribute 16,
/// or a DVD title without attribute 24, is keyed `title<scan title number, two digits>` ("t02-title07"). Def: T7.
/// Use: T7, T13, T16.
pub fn title_key(order: usize, title: &Title, dvd: bool) -> String {
    let source = if dvd {
        title.dvd_title.as_deref().map(str::trim).filter(|number| !number.is_empty()).map(|number| format!("title{number}"))
    } else {
        title.source_file.as_deref().map(file_stem).filter(|stem| !stem.is_empty()).map(str::to_string)
    };
    let source = source.unwrap_or_else(|| format!("title{:02}", title.number));
    format!("t{order:02}-{source}")
}

/// A source file's name without its folder and without its last extension ("00800.mpls" gives "00800", "00001.m2ts"
/// gives "00001"); a name that starts with its only dot is kept whole.
fn file_stem(source_file: &str) -> &str {
    let name = source_file.rsplit(|c: char| c == '/' || c == '\\').next().unwrap_or(source_file);
    match name.rfind('.') {
        Some(at) if at > 0 => &name[..at],
        _ => name,
    }
}

/// A planned title's role (the planner's view; remembered::TitleRole is the stored one): a feature or cut with the edition
/// name 8.4 files it under (None for a lone theatrical cut) and the planner's theatrical flag, or an episode assignment
/// (8.5), or an extra. Spec 6.1 step 5. Def: T7. Use: T11, T13, T15.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "role")]
pub enum PlannedRole {
    /// A feature or cut (8.3, 8.4); `edition` is the name `movie::edition_names` gives it; `theatrical` is the planner's
    /// `movie::Feature.theatrical` (the theatrical or main cut), false for an unnamed cut (edition None; the cases are
    /// listed at `movie::Feature.theatrical`, ruling J11) and for one of two or more structural rivals, which keep no
    /// edition until the owner names them.
    Feature { edition: Option<String>, theatrical: bool },
    /// An episode title (8.5).
    Episode(Episode),
    /// A ripped title the owner's answers leave out (T34-R5): it keeps its key, its record and its rip, and gets no
    /// decision, no remux and no path. Only a plan made again (`PlanInputs.earlier`) gives it. Def: phase 3 pull
    /// request 4.
    NotWanted,
    /// An extra (the what-to-keep design, part 9.5): `kind` says its folder, `name` is TheDiscDB's name for it, for a
    /// film or show that TheDiscDB names. It is no main title, gets no decision and never holds the job. Def:
    /// what-to-keep plan 6, T3.
    Extra {
        kind: ExtraKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

impl PlannedRole {
    /// Whether the title is an extra. Def: what-to-keep plan 6, T3.
    pub fn is_extra(&self) -> bool {
        matches!(self, PlannedRole::Extra { .. })
    }
}

/// One title of the plan, in plan order (spec 5's title key carries the position). Spec 6.1 step 5. Def: T7.
/// Use: T13, T15, T16.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlannedTitle {
    /// `title_key(position in Plan.titles, ..)`.
    pub key: String,
    /// The scan's title number.
    pub title: u32,
    pub role: PlannedRole,
    /// Attribute 9 in seconds.
    pub seconds: Option<u32>,
    /// Attribute 11 in bytes (section 7's Direct-mode space check adds them).
    pub size: Option<u64>,
    /// Attribute 16; None on a DVD.
    pub source_file: Option<String>,
    /// From 8.5's unmapped suggestions (never true for a remembered or reviewed title).
    pub suggested: bool,
    /// From a remembered decision or the owner's Assign titles (1.00).
    pub remembered: bool,
}

/// One pair of `lookup::discdb::match_titles`: a TheDiscDB title (its database index, the key) and the scan title it
/// matched. Spec 8.3 "Database titles are matched to scan titles". Def: T7. Use: T15, T16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiscDbMatch {
    /// The TheDiscDB title's index in the record (`DiscDbTitle.index`).
    pub discdb_index: u32,
    /// The scan title number it matched.
    pub title: u32,
}

/// What the planner saw, for the document and review (6.1 step 5 "Persist the plan with its evidence"). Def: T7. Use: T15.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlanEvidence {
    /// The disc's own name as the caller built it (`LookupInputs.name`).
    pub name: Option<DiscName>,
    /// 8.2's candidate filter, in title order.
    pub candidates: Vec<u32>,
    /// 8.2's groups of the candidates, a play-all group included.
    pub groups: Vec<Group>,
    /// 8.3 rule 3's rival groups (keys); empty for rules 1 and 2 and for TV.
    pub rivals: Vec<String>,
    /// The 8.3 rule that chose the movie titles; None for TV.
    pub title_rule: Option<TitleRule>,
    /// Every title comment (attribute 49) that is an 8.3 rule 2 label, whether or not Java was in use: (title, comment).
    pub labels: Vec<(u32, String)>,
    /// `lookup::discdb::match_titles` of the TheDiscDB record the plan used: one entry per matched database title, sorted
    /// by database index. A list of entries, not a map keyed by the index: the plan is read back inside `decide`'s
    /// untagged sections, whose buffered content cannot give an integer map key (the interfaces' "Keyed collections").
    pub discdb_matches: Vec<DiscDbMatch>,
    /// 8.1's runtime facts the structural pass gave the identification (6.1 step 5's order), kept so `refresh_identity`
    /// identifies again with the same facts once a pending lookup answers.
    pub runtime: RuntimeFacts,
    /// One plain sentence per step, in the order the planner took them.
    pub sentences: Vec<String>,
    /// The kind's TMDb match could not be read (T44-R12, Z4-33, T44-E2): the owner gave no kind, no TheDiscDB record
    /// was in hand and a lookup was pending, or the record followed (an earlier plan's, or
    /// `LookupInputs.kind_match_record`) is `Pending`. Not written when false, so a plan without it reads and writes
    /// as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kind_lookup_pending: bool,
    /// The kind's TMDb match was read and fit: this plan's pass took its kind from it (T44-E2), whatever a plan made
    /// again then does to the source (the owner's answers). Never true with `kind_lookup_pending`. Not written when
    /// false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kind_match_fit: bool,
}

impl PlanEvidence {
    /// The record of the kind's TMDb match this evidence holds (T44-E2): `Pending` with the mark, `Fit` with
    /// `kind_match_fit`, else `No`. Def: phase 4 pull request 4. Use: `plan`, `lazymkv-dev plan --planned`.
    pub fn kind_match_record(&self) -> KindMatchRecord {
        if self.kind_lookup_pending {
            KindMatchRecord::Pending
        } else if self.kind_match_fit {
            KindMatchRecord::Fit
        } else {
            KindMatchRecord::No
        }
    }
}

/// The plan document of 6.1 step 5. Def: T7. Use: T13, T15, T16.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub identity: Identity,
    pub kind: Kind,
    pub kind_source: KindSource,
    pub titles: Vec<PlannedTitle>,
    pub mode: Mode,
    /// `identity.confidence`: fixed here (8.8).
    pub identity_confidence: f64,
    /// The title rule's confidence after rule 4, or 1.00 for remembered or assigned titles (8.8); held at 0.60 when a
    /// search identity's kind contradicts the planned kind (`plan`'s provisional rule).
    pub title_confidence: f64,
    /// Sorted and unique: the identity's review reason, the title rule's, and the kind disagreement's
    /// (identity_ambiguous, with title_ambiguous unless assigned titles cover the titles) (8.8).
    pub reviews: Vec<ReviewReason>,
    pub notes: Vec<Noted>,
    /// The versions of the film that an answer on what to keep leaves out (`MoviePlan.left_out`): each one's scan title
    /// number and duration. The check of the film's length counts them beside the titles filed as the film
    /// (`film_too_short`, PU-1; KP3-E35). A plan made again keeps the list of the earlier plan, whose titles were
    /// ripped (`made_again`). Not written when empty, so the plan of a job without such an answer reads and writes as
    /// before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions_left_out: Vec<(u32, Option<u32>)>,
    /// The disc's number in its set, for the names of extras that have none of their own: TheDiscDB's
    /// (`DiscDbRecord::disc_number`), else the one in the disc's name. Only with the extras kept, so every other plan
    /// reads and writes as before. A plan made again keeps the earlier plan's. Def: what-to-keep plan 6, T3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc_number: Option<i64>,
    /// `wanted_languages` of the identity's original language (R4, 8.6 "Languages").
    pub wanted: Wanted,
    pub session: Option<SeasonSession>,
    pub evidence: PlanEvidence,
}

impl Plan {
    /// Every title whose role is not `PlannedRole::NotWanted`, in plan order (T34-R5), the extras among them. Def:
    /// phase 3 pull request 4.
    pub fn wanted_titles(&self) -> impl Iterator<Item = &PlannedTitle> {
        self.titles.iter().filter(|title| title.role != PlannedRole::NotWanted)
    }

    /// The titles that are filed as the film or the show, in plan order: `wanted_titles` without the extras. Def:
    /// what-to-keep plan 6, T3.
    pub fn main_titles(&self) -> impl Iterator<Item = &PlannedTitle> {
        self.wanted_titles().filter(|title| !title.role.is_extra())
    }

    /// The extras, in plan order. Def: what-to-keep plan 6, T3.
    pub fn extras(&self) -> impl Iterator<Item = &PlannedTitle> {
        self.titles.iter().filter(|title| title.role.is_extra())
    }

    /// Whether the title with this key is an extra; false for a key that the plan does not hold. Def: what-to-keep plan
    /// 6, T3.
    pub fn is_extra(&self, key: &str) -> bool {
        self.extras().any(|title| title.key == key)
    }
}

/// Everything the disc phase has at step 5. The disc name is `lookups.name` (the caller builds it once with
/// `lookup::name::disc_name` and searched with it). Def: T7. Use: T15.
pub struct PlanInputs<'a> {
    pub disc: &'a Disc,
    pub fingerprint: Option<&'a str>,
    pub disc_id: Option<&'a str>,
    pub lookups: LookupInputs<'a>,
    /// A remembered decision for this fingerprint (spec 5, 6.1 step 2 "A new job applies any remembered decisions").
    pub remembered: Option<&'a Remembered>,
    /// The owner's review decisions, when the plan is made again after review (phase 2 re-plans a copy job on approval).
    pub overrides: Option<&'a Overrides>,
    /// The plan the job's titles were ripped by, when the plan is made again after the rip (T34-R6); None for a first
    /// plan. Def: phase 3 pull request 4.
    pub earlier: Option<&'a Plan>,
    pub sessions: &'a [SeasonSession],
    pub library: &'a LibraryFacts,
    pub settings: &'a Settings,
}

/// 6.1 step 5 in order: candidates and groups (8.2); the kind (phase 4 design part 10's sources, `kind::disc_kind`;
/// source 3, `lookup::kind_match`, is read only without the owner's kind, following the record of the earlier plan,
/// else of `inputs.lookups.kind_match_record`, when there is one (T44-E2); the plan records what its pass did as
/// `PlanEvidence.kind_lookup_pending` or `kind_match_fit`, T44-R10 to R12; a film only the match made a film, on a disc
/// that structure, the name or rule 3.1 would have made TV, is held at 0.60 with title_ambiguous after rule 4,
/// `HELD_BY_TMDB_MATCH`, T44-R13, and rule 3.1 does not turn it to TV); the structural pass (8.3 rules 1 to 3, or 8.5)
/// to fill RuntimeFacts, running by_labels with `wanted_languages(None)` (8.3 rule 3.1's play-all, a group whose every
/// part is episode-length under OR1, makes the disc TV unless TheDiscDB states it is a movie, 8.2, when rule 3 runs
/// without 3.1 over every group, `movie::by_structure_as_movie`, so a play-all-shaped group is an ordinary rival; a
/// play-all of shorter parts, such as an extras playlist or a feature and its 10-minute credits clip, is not rule 3.1's
/// play-all title, and rule 3 runs directly, as TheDiscDB's movie kind would make it anyway; every play-all group of
/// any parts is left out of the episode-length groups, 8.5 "play all titles are dropped", OR15; on a DVD rule 3.1's
/// play-all is one by length, and those are left out of 8.2's test and the episodes' running times; the rule drops no
/// title, though one longer than an episode can be is no candidate of a TV plan no database maps (TheDiscDB's map can
/// hold a longer one), PU-16; when TheDiscDB does not state
/// the kind and rule 3 plans exactly one feature that is one of those play-all titles, the plan is held at 0.60 with
/// title_ambiguous and an evidence sentence for review, 8.3 rule 3.5 under ruling G1); identify (8.1) over
/// `inputs.lookups` with `remembered` set to `inputs.remembered.map(|r| r.tmdb)` and `reviewed` to
/// `inputs.overrides.and_then(|o| o.identity)`, after `record_to_fetch` is asked again with the planned kind (T42-R14):
/// when the kind changes its choice and a record of another identity than the chosen one is in hand, that record is
/// dropped, the TMDb lookup is pending and `RECORD_CHOSEN_AGAIN`'s sentence says so; in every other case nothing
/// changes; when `identity.original_language` is Some and not English, by_labels runs again, over the same candidates
/// (J5), with `wanted_languages(identity.original_language)` for a rule 2 plan only (a rule 1 plan's unlisted cut keeps
/// the variant chosen with English only, SR3) and its features replace the first pass's (cuts, editions and confidence
/// never change between the passes, only the variant chosen within a cut); `Plan.wanted` is
/// `wanted_languages(identity.original_language)` for every title rule (English only when the original language is
/// unknown or English); rule 4; a remembered decision (`remembered::apply_titles`) or the owner's Assign titles
/// (`overrides.titles`, which win) replace the planned titles and set title confidence to 1.00, and Set identity or a
/// remembered identity sets identity confidence to 1.00; TheDiscDB's map gives no episode name when the owner's
/// identity is not the one TheDiscDB names (8.9, F16); `overrides.season` fills a planned episode whose season is
/// None (else the disc name's season does); the mode; reviews and notes gathered (8.8: identity and title confidence
/// are fixed here). `Plan.titles` order (which fixes the keys' NN through `title_key(position, ..)`): movies in feature
/// order (database index order for rule 1, then each labelled cut TheDiscDB does not list in rule 2's cut order (OR5);
/// each cut's lowest title number for rule 2; group order for rule 3), TV by (season, first episode) with season None
/// last in title order. The identity is confirmed when its step is Reviewed, Remembered, DiscdbBoth or DiscdbOne (8.5
/// "when its identity is confirmed (by TheDiscDB or in review)"). With a mapped TV plan and the identity confirmed (or
/// assigned episodes), a TMDb show identity and a season, `Plan.session` is `tv::find(..)`'s session or
/// `SeasonSession::new(show_id, season, the record's episode_count for that season)`, with the plan's episodes assigned
/// (`assign` with the fingerprint, when given); with an unmapped plan the found session gives `start` (and the season
/// when none was parsed), and when the identity is confirmed and the season is known, `Plan.session` is that session or
/// a new one with the disc recorded and no episode assigned (spec 11 Set identity "attaches the disc to a season
/// session"); None otherwise. A search identity (TmdbOne, TmdbSeveral) whose kind is not the planned kind adds
/// identity_ambiguous and, unless assigned titles cover the titles (8.8: they stay at 1.00), holds the title confidence
/// at 0.60 with title_ambiguous (8.8 "Limits of D1"; a provisional rule: the spec leaves this case to the owner, and
/// the final review's ruling amends the brief's settled point 12; the mode rule rips such titles directly, T34-R3). The
/// mode is design part 8.1's (`mode`), and a film ripped directly below the threshold lists its whole candidate set,
/// each feature followed by the titles still in the running in its group (T34-R2), as does a film in copy mode
/// (T36-R7). With `inputs.earlier` the plan is made again after the rip from this work and the earlier plan
/// (`made_again`, T34-R6). Err when the disc has no title at all, for settings with an open question on what to keep
/// (`Settings::answers`), and for a plan made again whose title roles leave a ripped title out. Assigned titles replace
/// the planned ones whole (the owner's Assign titles when it names any title, else the remembered titles when they
/// apply under the answers, `Remembered::titles_apply`, and the scan matches every one of them that is not Ignored):
/// their review reasons go with them, a title they name that the scan lacks is left out, and they make the disc TV when
/// they assign only episodes and a movie when they assign only features (a sentence says so when the kind changes);
/// assigned episodes with a TMDb show identity join the season session as a mapped plan's do (8.5 "or in review").
/// Def: T7. Use: T15.
pub fn plan(inputs: &PlanInputs<'_>) -> Result<Plan, String> {
    plan_with(inputs, &inputs.settings.answers()?)
}

/// `plan` with the user's answers (the what-to-keep design, parts 5.3, 9.4 and 9.6). `Answers::before_choices` gives
/// the plan that `plan` describes. With other answers rule 2 chooses by the sound languages they name, and its second
/// pass runs also when the film's own language, once it is known, changes those; rule 3 looks for shorter versions of
/// the film; then, before rule 4, `movie::settle_versions` leaves only the version that the answers ask for (part 9.6),
/// `movie::take_variants` takes the variant of each cut that they ask for, and `movie::variant_notes` names what they
/// leave out. The checks of the running time, 8.1's and rule 4, count a version that is left out too (KP2-R7). With the
/// extras kept (part 9.5) they come after every other title, so the mode, the candidate set and the keys of the others
/// are what they are without them, and a note names the titles that are none because they are a loop. A title that the
/// owner's Assign titles calls an extra is one whatever the answers are; a plan without a main title has none (KP6-R3).
/// Def: what-to-keep plan 2, T6 and T7. Use: `plan`, and the tests of `keep::titles`.
pub(crate) fn plan_with(inputs: &PlanInputs<'_>, answers: &Answers) -> Result<Plan, String> {
    let disc = inputs.disc;
    let settings = inputs.settings;
    let keeps_extras = answers.keeps(Key::Extras) == Some(true);
    if disc.titles.is_empty() {
        return Err(NO_TITLE.to_string());
    }
    let name = inputs.lookups.name;
    let mut sentences = input_sentences(inputs);
    // T42-R7: the disc's own entries are released from the sessions before the planner reads them.
    let released: Option<Vec<SeasonSession>> =
        inputs.fingerprint.map(|fingerprint| tv::release(inputs.sessions, fingerprint));
    let sessions: &[SeasonSession] = released.as_deref().unwrap_or(inputs.sessions);

    // 8.3 first paragraph: the TheDiscDB record the scan's titles are matched against, the fingerprint's first (8.1).
    let discdb: Option<&DiscDbRecord> = inputs.lookups.discdb_by_fingerprint.or(inputs.lookups.discdb_by_disc_id);
    let matches = discdb.map(|record| match_titles(record, disc)).unwrap_or_default();
    sentences.push(discdb_sentence(&inputs.lookups, matches.len()));

    // 8.2: the candidates, their groups and the kind.
    let candidates = kind::candidate_filter(disc, settings);
    let groups = kind::groups(disc, &candidates);
    sentences.push(format!(
        "{} of {} titles pass the candidate filter, in {} groups",
        candidates.len(),
        disc.titles.len(),
        groups.len()
    ));
    // Phase 4 design part 10, source 1: the kind of the identity the owner gave in review, else of a remembered one.
    let owner = inputs
        .overrides
        .and_then(|overrides| overrides.identity)
        .or(inputs.remembered.map(|remembered| remembered.tmdb))
        .map(|tmdb| tmdb.kind);
    // 8.5 "play all titles are dropped" (OR15: any parts): no play-all group is an episode, so each is left out until none is.
    let (episode_groups, play_all_titles) = tv::without_play_all(&groups, disc.is_dvd);
    // PU-16: a DVD's play-alls by length are no episodes either, so the running times leave them out. The rule drops no
    // title: the plan's groups keep them, and only 8.2's episode length says whether one is a candidate.
    let timed = kind::without_play_all_by_length(&episode_groups, disc.is_dvd);
    let episode_seconds: Vec<u32> = kind::episode_length_groups(&timed).iter().map(|group| group.seconds).collect();
    // Phase 4 design part 10, source 3 (T44-R10 to R12, T44-E2): the one fitting TMDb match, read only without the
    // owner's kind. A plan made again follows the earlier plan's record of it, a replay the record it is given, so
    // making a plan again from its own result gives the same plan.
    let group_seconds: Vec<u32> = groups.iter().map(|group| group.seconds).collect();
    let (tmdb_match, kind_lookup_pending) = match owner {
        Some(_) => (None, false),
        None => {
            let mut lookups = inputs.lookups.clone();
            if let Some(earlier) = inputs.earlier {
                lookups.kind_match_record = Some(earlier.evidence.kind_match_record());
            }
            match kind_match(&lookups, &group_seconds, &episode_seconds, &mut sentences) {
                KindMatch::Fits(kind) => (Some(kind), false),
                KindMatch::Pending => (None, true),
                KindMatch::No => (None, false),
            }
        }
    };
    let kind_match_fit = tmdb_match.is_some();
    let (mut planned_kind, mut kind_source) = kind::disc_kind(owner, discdb, tmdb_match, &groups, disc.is_dvd, name);
    sentences.push(format!("the disc is {}: {}", kind_words(planned_kind), kind_source_words(kind_source)));
    // Z4-34 (T44-R13): a film only the match made a film, where structure or the name would have made the disc TV (or,
    // below, rule 3.1's play-all), is held whatever rule 3 finds.
    let mut held_by_match = kind_source == KindSource::TmdbMatch
        && planned_kind == Kind::Movie
        && kind::disc_kind(owner, discdb, None, &groups, disc.is_dvd, name).0 == Kind::Tv;

    // 8.3 rules 1 to 3 with English only (the original language comes with the identity), or 8.5's map.
    let english = wanted_languages(None);
    let mut found_movie: Option<MoviePlan> = None;
    let mut label_rule_reached = false;
    if planned_kind == Kind::Movie {
        match movie::movie_plan(disc, discdb, &matches, &groups, &english, settings, answers) {
            StructureOutcome::Plan(mut found) => {
                label_rule_reached = found.rule != TitleRule::Database;
                hold_a_play_all_feature(&mut found, kind_source, &play_all_titles);
                found_movie = Some(found);
            }
            StructureOutcome::PlayAll { group } => {
                label_rule_reached = true;
                let key = groups.get(group).map_or("", |found| found.key.as_str());
                if kind_source == KindSource::Discdb {
                    // 8.2 "TheDiscDB states the kind when it knows the disc": its movie stays a movie, so rule 3.1 does
                    // not apply and every play-all-shaped group is an ordinary rule 3 group (a multi-clip feature whose
                    // clips MakeMKV also lists is one).
                    sentences.push(format!(
                        "8.3 rule 3.1: group {key} is play-all shaped, but TheDiscDB states the disc is a movie (8.2), so \
                         rule 3 runs without 3.1"
                    ));
                    found_movie = Some(movie::by_structure_as_movie(disc, &groups, settings, answers));
                } else if matches!(kind_source, KindSource::Owner | KindSource::TmdbMatch) {
                    // Z4-34: rule 3.1 applies only to a kind from structure and the name, so the owner's film, and the
                    // film of the one fitting TMDb match, stand and rule 3 runs without 3.1 as for TheDiscDB's movie.
                    // Rule 3.5's hold still applies, and the match's film is held (T44-R13).
                    let whose = match kind_source {
                        KindSource::Owner => "the owner's identity",
                        _ => "the TMDb match",
                    };
                    sentences.push(format!(
                        "8.3 rule 3.1: group {key} is play-all shaped, but {whose} is a film (phase 4 design, part \
                         10), so rule 3 runs without 3.1"
                    ));
                    let mut found = movie::by_structure_as_movie(disc, &groups, settings, answers);
                    hold_a_play_all_feature(&mut found, kind_source, &play_all_titles);
                    found_movie = Some(found);
                    held_by_match |= kind_source == KindSource::TmdbMatch;
                } else {
                    planned_kind = Kind::Tv;
                    kind_source = KindSource::PlayAll;
                    sentences.push(format!("8.3 rule 3.1: group {key} is a play-all title, so the disc is TV (8.5)"));
                }
            }
        }
    }
    let mut mapped_tv = if planned_kind == Kind::Tv {
        discdb.and_then(|record| tv::by_discdb(record, &matches, &groups, disc.is_dvd))
    } else {
        None
    };

    // 8.1 "Runtime check": the structural pass's durations, before the TMDb match (6.1 step 5's order). A shorter
    // version that an answer leaves out counts too: TMDb's running time may be its own (KP2-R7).
    let runtime = RuntimeFacts {
        feature_seconds: found_movie.as_ref().map_or_else(Vec::new, |found| {
            let planned = found.features.iter().map(|feature| feature.title);
            let versions = planned.chain(found.left_out.iter().map(|(title, _)| *title));
            versions.filter_map(|title| disc.titles.get(&title).and_then(|title| title.seconds)).collect()
        }),
        longest_rival_seconds: found_movie.as_ref().and_then(|found| {
            groups.iter().filter(|group| found.rivals.contains(&group.key)).map(|group| group.seconds).max()
        }),
        episode_group_seconds: episode_seconds,
    };

    // 8.1 steps 1 to 6, after the owner's Set identity and a remembered identity (8.8: each sets 1.00).
    let mut lookups = inputs.lookups.clone();
    if let Some(remembered) = inputs.remembered {
        lookups.remembered = Some(remembered.tmdb);
    }
    if let Some(reviewed) = inputs.overrides.and_then(|overrides| overrides.identity) {
        lookups.reviewed = Some(reviewed);
    }
    // T42-R14: the record is chosen again with the planned kind. Only when the kind changes the choice, and a record
    // of another identity is in hand, is that record dropped and the TMDb lookup pending, so the next lookup round
    // fetches the chosen one. A reviewed, remembered or TheDiscDB identity is chosen whatever the kind.
    let chosen = record_to_fetch(&lookups, Some(planned_kind));
    if let (Some(chosen), Some(in_hand)) = (chosen, lookups.record) {
        if chosen != in_hand.identity && Some(chosen) != record_to_fetch(&lookups, None) {
            sentences.push(record_chosen_again(chosen, in_hand.identity));
            lookups.record = None;
            lookups.tmdb_pending = true;
        }
    }
    let identity = identify(&lookups, planned_kind, &runtime, settings);
    let record = lookups.record.filter(|record| identity.tmdb == Some(record.identity));

    // R4: the wanted languages, and 8.3 rule 2 again once the original language is known (Review Focus 6).
    let wanted = wanted_languages(identity.original_language.as_deref());
    if let Some(found) = found_movie.as_mut() {
        let candidates: BTreeSet<u32> = candidates.iter().copied().collect();
        // Answers other than today's can name the film's own language without English, so an English film adds one too.
        let own_adds_one = !answers.before_choices
            && Languages::of_sound(answers, &wanted) != Languages::of_sound(answers, &english);
        if found.rule == TitleRule::Labels && (!wanted.original_is_english || own_adds_one) {
            if let Some(again) = movie::by_labels(disc, &wanted, &candidates, answers) {
                sentences.push(format!(
                    "8.3 rule 2 chose each cut's variant again with the original language ({})",
                    own_language(&wanted).unwrap_or_default().join(", ")
                ));
                *found = again;
            }
        }
        // The what-to-keep design, parts 9.6 and 9.4: the version of the film and the variant of each cut that the
        // answers ask for, and what they leave out.
        movie::settle_versions(disc, discdb, found, answers);
        movie::take_variants(disc, found, &wanted, &candidates, answers);
        let left_out = movie::variant_notes(disc, found, &wanted, &candidates, answers);
        found.notes.extend(left_out);
    }

    // 8.3 rule 4, once TMDb's runtime is known.
    let runtime_min = record.filter(|record| record.identity.kind == TmdbKind::Movie).and_then(|record| record.runtime);
    let mut found_movie = found_movie.map(|found| movie::runtime_sanity(found, runtime_min));
    // T44-R13: the hold of a film only the match made a film, put on the film's plan before its titles are taken.
    if let (true, Some(found)) = (held_by_match, found_movie.as_mut()) {
        found.hold_ambiguous(HELD_BY_TMDB_MATCH.to_string());
    }

    // 8.9 (F16): the map's episode names are for the show TheDiscDB names only. Under another identity the owner gave,
    // in review or remembered, each episode keeps its season and numbers and no name, as in a plan made again
    // (`unnamed`). An extra keeps its kind and no name too, but an entry without a TMDb ID is asked for its title
    // (KP6-E22).
    let given = lookups.reviewed.or(lookups.remembered);
    let another_identity = given.is_some() && given != discdb_identity(&lookups);
    if let (true, Some(found)) = (another_identity, mapped_tv.as_mut()) {
        for item in &mut found.episodes {
            item.episode.name = None;
        }
    }

    // 8.5: the map, or the suggestions from the season session's next unassigned episode.
    let season_hint = inputs.overrides.and_then(|overrides| overrides.season).or_else(|| name.and_then(|name| name.season));
    let show = identity.tmdb.filter(|tmdb| tmdb.kind == TmdbKind::Tv);
    let mut planned = match (found_movie, mapped_tv) {
        (Some(found), _) => Planned::Movie(found),
        (None, Some(found)) => Planned::Tv(found),
        (None, None) => {
            let disc_number = name.and_then(|name| name.disc);
            let (season, start, found) = match show.map(|show| tv::find(sessions, show.id, season_hint)) {
                Some(Found::Session(session)) | Some(Found::SingleOpen(session)) => {
                    let gives = format!("season session {} gives season {}", session.file_name(), session.season);
                    let next = session.next_unassigned();
                    sentences.push(match tv::first_unknown(disc_number, Some(session)) {
                        Some(_) => gives,
                        None => format!("{gives} and starts the suggestions at episode {next}"),
                    });
                    (Some(session.season), next, Some(session))
                }
                Some(Found::Ambiguous) => {
                    sentences.push("the show has several open season sessions: review asks for the season (8.5)".to_string());
                    (season_hint, 1, None)
                }
                Some(Found::None) | None => (season_hint, 1, None),
            };
            // T42-R7: the session the suggestions start from, as stored, held entries of this disc.
            if let (Some(show), Some(fingerprint)) = (show, inputs.fingerprint) {
                let stored = match (found, tv::find(inputs.sessions, show.id, season_hint)) {
                    (Some(now), _) => tv::find(inputs.sessions, show.id, Some(now.season)),
                    (None, was) => was,
                };
                if let Found::Session(session) | Found::SingleOpen(session) = stored {
                    if session.assigned.iter().any(|entry| entry.fingerprint == fingerprint) {
                        sentences.push(own_entries_do_not_count(&session.file_name()));
                    }
                }
            }
            let episodes = record.and_then(|record| season.and_then(|season| record.season(season)));
            // T43-R4: the suggestions follow the order measured for the disc's format.
            let order = tv::suggest_order(tv::disc_format(disc));
            // PU-15: a later disc is suggested no episode number when no known disc holds episode 1.
            let unknown = tv::first_unknown(disc_number, found);
            sentences.extend(unknown.map(|disc_number| first_episode_asked(disc_number, season, found)));
            let start = Some(start).filter(|_| unknown.is_none());
            Planned::Tv(tv::unmapped(&episode_groups, disc, order, season, start, episodes, found, keeps_extras))
        }
    };
    if let Planned::Tv(found) = &mut planned {
        for item in &mut found.episodes {
            if item.episode.season.is_none() {
                item.episode.season = season_hint;
            }
        }
    }

    let (title_rule, rivals, mut notes) = match &planned {
        Planned::Movie(found) => {
            sentences.extend(found.evidence.iter().cloned());
            (Some(found.rule), found.rivals.clone(), found.notes.clone())
        }
        Planned::Tv(found) => {
            sentences.extend(found.evidence.iter().cloned());
            (None, Vec::new(), Vec::new())
        }
    };
    let versions_left_out = match &planned {
        Planned::Movie(found) => found.left_out.clone(),
        Planned::Tv(_) => Vec::new(),
    };
    if label_rule_reached && !disc.java_in_use && !disc.is_dvd {
        notes.push(Noted { note: Note::LabelRuleUnavailable, stream: None, detail: LABEL_RULE_UNAVAILABLE.to_string() });
    }

    // The titles in plan order (which fixes the keys): assigned titles (spec 5, 11) replace the planned ones at 1.00.
    let assigned = assigned_roles(inputs, answers, &mut sentences);
    let (entries, mut title_confidence, mut title_reviews) = match &assigned {
        Some(roles) => {
            let (assigned_kind, entries) = assigned_entries(roles, disc, inputs.library, planned_kind, &mut sentences);
            if assigned_kind != planned_kind {
                sentences.push(format!("the assigned titles make the disc {}", kind_words(assigned_kind)));
            }
            planned_kind = assigned_kind;
            (entries, REMEMBERED_CONFIDENCE, Vec::new())
        }
        None => match &planned {
            Planned::Movie(found) => {
                (movie_entries(found, inputs.library, false), found.confidence, found.reviews.clone())
            }
            Planned::Tv(found) => (tv_entries(found), found.confidence, found.reviews.clone()),
        },
    };
    // Design part 8.1: a film's candidate set is its features and the titles still in the running in each group rule
    // 3.4 could not pick; a TV plan's, and assigned titles', is the titles they list.
    let candidate_count = match (&assigned, &planned) {
        (None, Planned::Movie(found)) => found.candidates(),
        _ => entries.len(),
    };
    let mut titles = planned_titles(disc, entries);

    // The season session (8.5 "A disc joins a session when its identity is confirmed (by TheDiscDB or in review)"): a
    // mapped TV disc whose identity is confirmed (TheDiscDB, a remembered decision or the owner's Set identity; a search
    // identity is not), or episodes assigned in review, join it with their episodes; an unmapped TV disc whose identity
    // is confirmed is attached to it with no episode (spec 11 Set identity "attaches the disc to a season session").
    let confirmed = matches!(
        identity.step,
        IdentityStep::Reviewed | IdentityStep::Remembered | IdentityStep::DiscdbBoth | IdentityStep::DiscdbOne
    );
    let (joins, attaches) = if planned_kind != Kind::Tv {
        (false, false)
    } else {
        match &assigned {
            Some(_) => (titles.iter().any(|planned| matches!(planned.role, PlannedRole::Episode(_))), false),
            None => match &planned {
                Planned::Tv(found) if found.mapped => (confirmed, false),
                Planned::Tv(_) => (false, confirmed),
                Planned::Movie(_) => (false, false),
            },
        }
    };
    let session = match show {
        Some(show) if joins || attaches => {
            join_session(sessions, show, record, inputs.fingerprint, &titles, joins, &mut sentences)
        }
        _ => None,
    };

    // Not settled by the spec (left to the owner): a search identity of the other kind than the planned disc holds it
    // for review (D1), since its runtime check was its own kind's (8.1). The planned titles may then be the wrong ones
    // (a TV disc planned as a movie keeps one feature), so they are held at 0.60 with title_ambiguous (8.8 "Limits of
    // D1"); the mode rule then rips them directly (T34-R3), and a wrong one needs the disc again (rip-again). Assigned
    // titles stay at 1.00.
    let kind_review = kind_disagreement(&identity, planned_kind, &mut sentences);
    if kind_review.is_some() && assigned.is_none() {
        title_confidence = title_confidence.min(movie::AMBIGUOUS_TITLE_CONFIDENCE);
        title_reviews.push(ReviewReason::TitleAmbiguous);
        sentences.push(format!(
            "the kind contradiction holds the titles at {title_confidence:.2} with title_ambiguous (8.8 Limits of D1)"
        ));
    }

    // 8.8: identity and title confidence are fixed here; the mode follows the title confidence, the kind and the
    // candidate set (6.2, 6.3, design part 8.1).
    let reviews = sorted_unique(identity.review.into_iter().chain(title_reviews).chain(kind_review).collect());
    let planned_mode = mode(planned_kind, title_confidence, candidate_count, settings);
    sentences.push(mode_sentence(planned_kind, title_confidence, candidate_count, settings));
    // T34-R2: a film ripped directly below the threshold lists its whole candidate set, so every candidate has a key
    // and a rip. T36-R7: so does a film in copy mode, whose hold after the copy offers these titles and whose fallback
    // takes the first of them. Assigned titles are never widened.
    if let (None, Planned::Movie(found)) = (&assigned, &planned) {
        if title_confidence < settings.auto_threshold && candidate_count > found.features.len() {
            titles = planned_titles(disc, movie_entries(found, inputs.library, true));
        }
    }
    // The what-to-keep design, part 9.5: the extras come last, after the mode and the widening.
    let mut found = extras::Selected::default();
    if !titles.is_empty() {
        let roles = assigned.as_ref();
        if keeps_extras {
            found = kept_extras(inputs, discdb, &titles, &planned, roles, &versions_left_out);
        }
        if given.is_some_and(|given| !discdb_entry_is_of(&lookups, given)) {
            found.extras.iter_mut().for_each(|extra| extra.name = None);
        }
        add_titles(disc, &mut titles, extra_entries(found.extras, roles));
    }
    sentences.extend(found.evidence);
    notes.extend(loops_note(&found.loops, &titles));
    let in_the_name = || name.and_then(|name| name.disc).map(i64::from);
    let of_the_set = || discdb.and_then(DiscDbRecord::disc_number).filter(|number| *number > 0).or_else(in_the_name);
    let disc_number = keeps_extras.then(of_the_set).flatten();
    let identity_confidence = identity.confidence;
    let labels = label_evidence(disc);
    let planned = Plan {
        identity,
        kind: planned_kind,
        kind_source,
        titles,
        mode: planned_mode,
        identity_confidence,
        title_confidence,
        reviews,
        notes,
        versions_left_out,
        disc_number,
        wanted,
        session,
        evidence: PlanEvidence {
            name: name.cloned(),
            candidates,
            groups,
            rivals,
            title_rule,
            labels,
            discdb_matches: matches.iter().map(|(&discdb_index, &title)| DiscDbMatch { discdb_index, title }).collect(),
            runtime,
            sentences,
            kind_lookup_pending,
            kind_match_fit,
        },
    };
    match inputs.earlier {
        Some(earlier) => made_again(planned, earlier, inputs.overrides, keeps_extras, &found.loops),
        None => Ok(planned),
    }
}

/// `extras::select` for a plan with the extras kept (the what-to-keep design, part 9.5), beside `titles`, those that
/// the plan has. `roles` are the assigned titles and `versions_left_out` the film's versions that the answers leave
/// out. A title that the user calls an extra is not among the loops.
fn kept_extras(
    inputs: &PlanInputs<'_>,
    record: Option<&DiscDbRecord>,
    titles: &[PlannedTitle],
    planned: &Planned,
    roles: Option<&BTreeMap<u32, TitleRole>>,
    versions_left_out: &[(u32, Option<u32>)],
) -> extras::Selected {
    // KP6-R12: a show's suggestion that the other episodes fit without is neither filed nor an extra. The review asks
    // for it. Assigned titles say it themselves.
    let suggestions: BTreeSet<u32> = match (roles, planned) {
        (None, Planned::Tv(found)) => {
            found.episodes.iter().filter(|item| item.left_out).map(|item| item.title).collect()
        }
        _ => BTreeSet::new(),
    };
    let is_filed = |planned: &&PlannedTitle| !suggestions.contains(&planned.title);
    let is_episode = |planned: &&PlannedTitle| matches!(planned.role, PlannedRole::Episode(_));
    let filed: Vec<u32> = titles.iter().filter(is_filed).map(|planned| planned.title).collect();
    let numbered: Vec<u32> = titles.iter().filter(is_filed).filter(is_episode).map(|planned| planned.title).collect();
    let says = |role: TitleRole| -> BTreeSet<u32> {
        roles.into_iter().flatten().filter(|(_, given)| **given == role).map(|(number, _)| *number).collect()
    };
    let by_the_user = says(TitleRole::Extra);
    let mut passed = says(TitleRole::Ignored);
    passed.extend(versions_left_out.iter().map(|(number, _)| *number));
    passed.extend(suggestions);
    passed.retain(|number| !by_the_user.contains(number));
    let settled = Settled { titles: &filed, numbered: &numbered, passed: &passed };
    let mut found = extras::select(inputs.disc, record, &settled, inputs.settings.minlength_s);
    found.loops.retain(|number| !by_the_user.contains(number));
    found
}

/// The entries of the extras that the rule found, in their order, then of the others that the assigned titles call an
/// extra: of no known kind, without a name.
fn extra_entries(found: Vec<extras::Extra>, roles: Option<&BTreeMap<u32, TitleRole>>) -> Vec<Entry> {
    let entry = |title, kind, name, remembered| Entry {
        title,
        role: PlannedRole::Extra { kind, name },
        suggested: false,
        remembered,
    };
    let mut entries: Vec<Entry> =
        found.into_iter().map(|extra| entry(extra.title, extra.kind, extra.name, false)).collect();
    for (&title, _) in roles.into_iter().flatten().filter(|(_, role)| matches!(role, TitleRole::Extra)) {
        match entries.iter_mut().find(|entry| entry.title == title) {
            Some(entry) => entry.remembered = true,
            None => entries.push(entry(title, ExtraKind::Other, None, true)),
        }
    }
    entries
}

/// The note that names the titles that are no extras because they are a loop (`extras::Selected.loops`), without those
/// of the plan's `titles` that are wanted or that the user has answered about. Use: `plan_with`, `made_again`.
fn loops_note(loops: &[u32], titles: &[PlannedTitle]) -> Option<Noted> {
    let is_settled = |number: &u32| {
        let of_the_plan = titles.iter().find(|planned| planned.title == *number);
        of_the_plan.is_some_and(|planned| planned.remembered || planned.role != PlannedRole::NotWanted)
    };
    let loops: Vec<u32> = loops.iter().copied().filter(|number| !is_settled(number)).collect();
    extras::loops_words(&loops).map(|detail| Noted { note: Note::ExtraLeftOut, stream: None, detail })
}

/// The evidence sentence of a film only the kind's TMDb match made a film, on a disc that structure, the name or rule
/// 3.1's play-all would have made TV: its plan is held (T44-R13, Z4-34). Def: phase 4 pull request 4.
pub const HELD_BY_TMDB_MATCH: &str = "the TMDb match makes the disc a film where structure, the name or a play-all \
     would have made it TV, so the plan is held at 0.60 for review (phase 4 design, part 10)";

/// G1, 8.3 rule 3.5: rule 3's only feature is itself 8.5's play-all shape (a play-all of short parts, or extras longer
/// than the film), so filing it alone may file the wrong content; the plan is held for review. The mode rule then rips
/// it directly (T34-R3). A disc TheDiscDB knows as a movie keeps such a feature as an ordinary rival (F4); the owner's
/// film does not (phase 4 design, part 10).
fn hold_a_play_all_feature(found: &mut MoviePlan, kind_source: KindSource, play_all_titles: &[u32]) {
    if kind_source != KindSource::Discdb
        && found.rule == TitleRule::Structure
        && matches!(found.features.as_slice(), [feature] if play_all_titles.contains(&feature.title))
    {
        let title = found.features[0].title;
        found.hold_ambiguous(format!(
            "8.3 rule 3.5: the only feature, title {title}, is a play-all of other titles (8.5), so the plan is held \
             at 0.60 for review"
        ));
    }
}

/// The evidence sentence (phase 4 design 8.5) for a season session whose entries of the disc being planned were
/// released: they do not count as taken, so the suggestions start where they began. Def: phase 4 pull request 2.
pub fn own_entries_do_not_count(session_file: &str) -> String {
    format!("this disc's own entries in season session {session_file} do not count as taken (8.5)")
}

/// The evidence sentence of a disc whose first episode is not known (`tv::first_unknown`, PU-15): `disc_number` is its
/// number, `season` its season when it is known, and `session` that season's session, without the disc's own entries.
fn first_episode_asked(disc_number: u32, season: Option<u32>, session: Option<&SeasonSession>) -> String {
    let why = match (season, session) {
        (None, _) => "its season is not known",
        (Some(_), Some(session)) if !session.assigned.is_empty() => "no known disc of the season holds episode 1",
        (Some(_), _) => "no earlier disc of the season is known",
    };
    format!("the disc's name says disc {disc_number} and {why}: review asks for its first episode (8.5)")
}

/// The evidence sentence of a plan made again after the rip (T34-R6). Def: phase 3 pull request 4.
pub const MADE_AGAIN: &str =
    "the plan was made again after the rip: every ripped title keeps its key (phase 3 design, part 6.5)";

/// Ruling T34-R6: the plan made again from `fresh`, the usual work with the owner's answers, and `earlier`, the plan
/// the titles were ripped by. Kept from `earlier`: every title with its key, order, length, size and source file; the
/// mode, the notes and the versions left out. From `fresh`: the identity, its confidence, its review reasons
/// (identity_unknown and identity_ambiguous) and the wanted languages, and the evidence, to which `MADE_AGAIN` is
/// added. With title roles in `answers`: each title's role from them, with the edition name `fresh` gave it (an episode
/// role gives its season and numbers), and `NotWanted` for a title they ignore. A title they name as `earlier` gave it
/// keeps `earlier`'s episode, its name included (`kept_episode`). The title confidence is 1.00 and the title reasons
/// are gone; a ripped title they do not name is an Err. Without them: the roles, the title confidence and the title
/// reasons (`earlier`'s reviews less its identity reasons, as `refresh_identity` takes them) stay, and with a season
/// answer each episode with no season takes it. With or without title roles, `earlier`'s episode names are for its own
/// identity only (the review sheet's rule, T43-E17): when `fresh`'s TMDb identity is another, no title keeps one
/// (`unnamed`). The kind (T43-R16) is `answered_kind`'s, with source `Owner`, else `earlier`'s with its source. The
/// season session is `fresh`'s when the answers hold an identity or a season, else `earlier`'s. Since only `earlier`'s
/// kept parts and the usual work go in, making it again from its own result gives the same plan.
///
/// An extra that the answers do not name stays one, with or without title roles, with `fresh`'s kind and name when that
/// has them, else its own (`extra_again`). With the extras kept (`keeps_extras`) a plan in copy mode leaves no other
/// title open either (`answered_title`). The note about the loops is made anew from `loops`, the fresh plan's
/// (`loops_note`). The disc's number is `earlier`'s, else `fresh`'s.
fn made_again(
    fresh: Plan,
    earlier: &Plan,
    answers: Option<&Overrides>,
    keeps_extras: bool,
    loops: &[u32],
) -> Result<Plan, String> {
    let identity_reason = |reason: &ReviewReason| {
        matches!(reason, ReviewReason::IdentityUnknown | ReviewReason::IdentityAmbiguous)
    };
    let same_identity = fresh.identity.tmdb == earlier.identity.tmdb;
    let ripped: Vec<PlannedTitle> = match same_identity {
        true => earlier.titles.clone(),
        false => earlier.titles.iter().map(unnamed).collect(),
    };
    let settles_open = keeps_extras && earlier.mode == Mode::Copy;
    let (mut titles, title_confidence, title_reviews) = match answers.filter(|answers| !answers.titles.is_empty()) {
        Some(answers) => {
            let titles = ripped
                .iter()
                .map(|ripped| answered_title(ripped, answers, &fresh, same_identity, settles_open))
                .collect::<Result<Vec<_>, String>>()?;
            (titles, REMEMBERED_CONFIDENCE, Vec::new())
        }
        None => (
            ripped.into_iter().map(|title| with_its_extra(title, &fresh, same_identity)).collect(),
            earlier.title_confidence,
            earlier.reviews.iter().copied().filter(|reason| !identity_reason(reason)).collect(),
        ),
    };
    // T43-R16: a season answer with no title role fills each episode that has no season.
    if let Some(season) = answers.filter(|answers| answers.titles.is_empty()).and_then(|answers| answers.season) {
        for title in &mut titles {
            if let PlannedRole::Episode(episode) = &mut title.role {
                episode.season = episode.season.or(Some(season));
            }
        }
    }
    let (kind, kind_source) = match answers.and_then(answered_kind) {
        Some(kind) => (kind, KindSource::Owner),
        None => (earlier.kind, earlier.kind_source),
    };
    let session = if answers.is_some_and(|answers| answers.identity.is_some() || answers.season.is_some()) {
        fresh.session
    } else {
        earlier.session.clone()
    };
    let identity_reviews = fresh.reviews.iter().copied().filter(|reason| identity_reason(reason));
    let reviews = sorted_unique(identity_reviews.chain(title_reviews).collect());
    let mut notes = earlier.notes.clone();
    notes.retain(|noted| noted.note != Note::ExtraLeftOut);
    notes.extend(loops_note(loops, &titles));
    let mut evidence = fresh.evidence;
    evidence.sentences.push(MADE_AGAIN.to_string());
    Ok(Plan {
        identity: fresh.identity,
        kind,
        kind_source,
        titles,
        mode: earlier.mode,
        identity_confidence: fresh.identity_confidence,
        title_confidence,
        reviews,
        notes,
        versions_left_out: earlier.versions_left_out.clone(),
        disc_number: earlier.disc_number.or(fresh.disc_number),
        wanted: fresh.wanted,
        session,
        evidence,
    })
}

/// T43-R16, the kind the owner's answers give a plan made again: TV when every title role but `Ignored` and `Extra`
/// is `Episodes`, a film when every one is `Feature` or `Cut`, and the kind of the identity answer when they give no
/// such role; None when they mix the two or give neither, and the earlier plan's kind stays.
fn answered_kind(answers: &Overrides) -> Option<Kind> {
    let says_a_kind = |role: &&TitleRole| !matches!(role, TitleRole::Ignored | TitleRole::Extra);
    let roles: Vec<&TitleRole> = answers.titles.iter().map(|entry| &entry.role).filter(says_a_kind).collect();
    if roles.is_empty() {
        return answers.identity.map(|tmdb| Kind::from(tmdb.kind));
    }
    if roles.iter().all(|role| matches!(role, TitleRole::Episodes { .. })) {
        Some(Kind::Tv)
    } else if roles.iter().all(|role| matches!(role, TitleRole::Feature | TitleRole::Cut { .. })) {
        Some(Kind::Movie)
    } else {
        None
    }
}

/// Ruling T36-R15, the fallback of a plan in copy mode: the plan with mode Direct and its first `max` titles (the
/// setting `direct_candidates_max`), each with its key, and nothing else changed. The extras stay too, and none of them
/// counts. None when `max` is 0 or the plan has no title but extras: there is nothing to fall back to. Def: phase 3
/// pull request 6. Use: the engine's copy step.
pub fn fallen_back(plan: &Plan, max: u32) -> Option<Plan> {
    let count = usize::try_from(max).unwrap_or(usize::MAX);
    let kept: BTreeSet<&str> =
        plan.titles.iter().filter(|title| !title.role.is_extra()).take(count).map(|title| title.key.as_str()).collect();
    if kept.is_empty() {
        return None;
    }
    let stays = |title: &&PlannedTitle| title.role.is_extra() || kept.contains(title.key.as_str());
    Some(Plan { mode: Mode::Direct, titles: plan.titles.iter().filter(stays).cloned().collect(), ..plan.clone() })
}

/// Ruling T36-R8, what the hold after the copy offers: the plan's titles. A plan with none gets one title per number
/// of `numbers`, in that order: not wanted until the owner gives it a role, keyed `title_key(position, .., dvd)`, with
/// the scan's length, size and source file. A number `disc` does not list is left out, and the next title takes its
/// position. Def: phase 3 pull request 6. Use: the engine's copy step.
pub fn offering(plan: &Plan, disc: &Disc, numbers: &[u32], dvd: bool) -> Plan {
    if !plan.titles.is_empty() {
        return plan.clone();
    }
    let mut titles: Vec<PlannedTitle> = Vec::with_capacity(numbers.len());
    for number in numbers {
        if let Some(title) = disc.titles.get(number) {
            titles.push(PlannedTitle {
                key: title_key(titles.len(), title, dvd),
                title: *number,
                role: PlannedRole::NotWanted,
                seconds: title.seconds,
                size: title.size,
                source_file: title.source_file.clone(),
                suggested: false,
                remembered: false,
            });
        }
    }
    Plan { titles, ..plan.clone() }
}

/// A ripped title as another identity's plan takes it (design 8.9): an episode keeps its season and numbers and loses
/// its name, which is the earlier show's. An extra keeps its kind and loses its name. Def: phase 4 pull request 5. Use:
/// `made_again`.
fn unnamed(ripped: &PlannedTitle) -> PlannedTitle {
    let mut title = ripped.clone();
    match &mut title.role {
        PlannedRole::Episode(episode) => episode.name = None,
        PlannedRole::Extra { name, .. } => *name = None,
        PlannedRole::Feature { .. } | PlannedRole::NotWanted => {}
    }
    title
}

/// Design 8.9, phase 4 pull request 5: the episode a planned title keeps under the owner's role `given`, or None. A
/// title the owner names as a database gave it keeps the plan's episode, its name included while the plan's identity
/// is the same: `given` is an episodes answer with the planned episode's numbers, the planned season is the same or
/// not known, and the planned title is not a suggestion. The kept episode takes the answer's season. A suggestion
/// confirmed as suggested keeps nothing, so it has no name (T43-E20). Called by `answered_title` and
/// `decision::filed_role`, so the two cannot differ. The identity is not looked at here: `made_again` takes the names
/// off the titles when it changes, before either caller sees them.
pub(crate) fn kept_episode(planned: &PlannedTitle, given: &TitleRole) -> Option<Episode> {
    let (TitleRole::Episodes { season, episodes }, PlannedRole::Episode(episode)) = (given, &planned.role) else {
        return None;
    };
    let same_season = episode.season.is_none_or(|known| known == *season);
    (!planned.suggested && same_season && episode.episodes == *episodes)
        .then(|| Episode { season: Some(*season), ..episode.clone() })
}

/// The role as an extra of a ripped title in a plan made again: the usual work's (`fresh`), since the first plan may
/// have been made for another film or before TheDiscDB answered, else the one it had; None when neither is an extra.
/// With the `same_identity` in both plans it keeps the name it had where the usual work has none, and the kind where
/// the usual work knows no better than `Other`.
fn extra_again(ripped: &PlannedTitle, fresh: &Plan, same_identity: bool) -> Option<PlannedRole> {
    let had = Some(&ripped.role).filter(|role| role.is_extra());
    let found = fresh.extras().find(|planned| planned.title == ripped.title).map(|planned| &planned.role);
    match (had, found) {
        (Some(PlannedRole::Extra { kind: its_kind, name }), Some(PlannedRole::Extra { kind, name: None }))
            if same_identity =>
        {
            Some(PlannedRole::Extra { kind: better_kind(*kind, *its_kind), name: name.clone() })
        }
        _ => found.or(had).cloned(),
    }
}

/// `kind`, but for `Other`, which says that nothing is known: then the kind it `had`.
fn better_kind(kind: ExtraKind, had: ExtraKind) -> ExtraKind {
    if kind == ExtraKind::Other { had } else { kind }
}

/// The titles of `plan` with a kind and a name for each extra that has no name, where TheDiscDB's entry in `lookups`
/// describes it (KP6-E22): what a plan made with the entry says of it. The name is taken only from an entry of the
/// film or show in hand, as there. Every other title stays, and so does an extra with a name.
fn extras_named_late(plan: &Plan, lookups: &LookupInputs<'_>, disc: &Disc) -> Vec<PlannedTitle> {
    let mut titles = plan.titles.clone();
    let Some(entry) = lookups.discdb_by_fingerprint.or(lookups.discdb_by_disc_id) else { return titles };
    let given = lookups.reviewed.or(lookups.remembered);
    let is_of_it = given.is_none_or(|given| discdb_entry_is_of(lookups, given));
    let filed: Vec<u32> = plan.main_titles().map(|title| title.title).collect();
    let described = extras::described(disc, entry, &filed);
    for title in &mut titles {
        let Some(found) = described.get(&title.title) else { continue };
        if let PlannedRole::Extra { kind, name: name @ None } = &mut title.role {
            *kind = better_kind(found.kind, *kind);
            *name = found.name.clone().filter(|_| is_of_it);
        }
    }
    titles
}

/// `ripped`, an extra with the role of `extra_again`. Every other title stays as it is.
fn with_its_extra(ripped: PlannedTitle, fresh: &Plan, same_identity: bool) -> PlannedTitle {
    match extra_again(&ripped, fresh, same_identity).filter(|_| ripped.role.is_extra()) {
        Some(role) => PlannedTitle { role, ..ripped },
        None => ripped,
    }
}

/// A ripped title under the owner's title roles (T34-R6): `NotWanted` when they ignore it, the episode it keeps when
/// they name it as the earlier plan gave it (`kept_episode`), else the role the usual work's assigned titles gave its
/// scan title. It stays a title of the owner's answers (remembered, not suggested).
///
/// An extra has the kind and the name of the usual work, else those it had (`extra_again`), else `Other` and no name. A
/// title that is not named is an Err, but for an extra, which stays one. With `settles_open` (the extras kept, after a
/// copy of the disc) any other title that is not named is an extra too when the usual work calls it one, else
/// `NotWanted`: the user saw the copy's titles and named the ones to file. Neither is a title of the answers.
fn answered_title(
    ripped: &PlannedTitle,
    answers: &Overrides,
    fresh: &Plan,
    same_identity: bool,
    settles_open: bool,
) -> Result<PlannedTitle, String> {
    let extra = extra_again(ripped, fresh, same_identity);
    let Some(given) = answers.title_role(ripped.title) else {
        let role = match extra {
            Some(role) if ripped.role.is_extra() || settles_open => role,
            None if settles_open => PlannedRole::NotWanted,
            _ => return Err(format!("the owner's Assign titles does not name title {} ({})", ripped.title, ripped.key)),
        };
        let remembered = ripped.remembered && ripped.role.is_extra();
        return Ok(PlannedTitle { role, suggested: false, remembered, ..ripped.clone() });
    };
    let role = match (given, kept_episode(ripped, given)) {
        (TitleRole::Ignored, _) => PlannedRole::NotWanted,
        (TitleRole::Extra, _) => extra.unwrap_or(PlannedRole::Extra { kind: ExtraKind::Other, name: None }),
        (_, Some(kept)) => PlannedRole::Episode(kept),
        _ => fresh
            .titles
            .iter()
            .find(|planned| planned.title == ripped.title)
            .map(|planned| planned.role.clone())
            .ok_or_else(|| format!("title {} ({}) of the earlier plan is not in the scan", ripped.title, ripped.key))?,
    };
    Ok(PlannedTitle { role, suggested: false, remembered: true, ..ripped.clone() })
}

/// The start of the evidence sentence `plan` adds when the record chosen with the disc's kind is not the one in hand
/// (sentence 14, T42-R14).
pub const RECORD_CHOSEN_AGAIN: &str = "the record is chosen again with the disc's kind (8.1): ";

/// Sentence 14: "tmdb tv/99 in place of tmdb movie/97, which the next lookup round asks for" after
/// `RECORD_CHOSEN_AGAIN`.
fn record_chosen_again(chosen: TmdbIdentity, in_hand: TmdbIdentity) -> String {
    format!(
        "{RECORD_CHOSEN_AGAIN}tmdb {}/{} in place of tmdb {}/{}, which the next lookup round asks for",
        chosen.kind.as_str(),
        chosen.id,
        in_hand.kind.as_str(),
        in_hand.id
    )
}

/// The start of the evidence sentence `refresh_identity` adds; a plan whose sentences hold one was planned with a lookup
/// pending (8.1). `lazymkv-dev compare-job` reads it for that (pull request 7's notes, call 4).
pub const REFRESHED_IDENTITY: &str = "the identity was made again with the answered lookups (8.1): ";

/// Spec 8.1 after AwaitingLookup ("If TheDiscDB or TMDb cannot be reached, ... planning proceeds on structure alone and
/// the lookup is recorded as pending. After eject the job waits in AwaitingLookup, retrying hourly, before the file
/// phase decides anything"): the plan with its identity made again from the answered lookups. `identify` runs again
/// over `lookups` with the plan's kind and the runtime facts the plan identified with (`PlanEvidence.runtime`); a
/// Remembered or Reviewed identity stays (the plan's identity is passed as `remembered` or `reviewed` when `lookups`
/// gives none). The ripped titles (their keys and roles), the title confidence, the mode, the notes, the versions left
/// out and the season session are kept: the disc is gone, so the titles cannot change. Only an extra without a name
/// takes its kind and its name from the answer, read against `scan`, the disc's (`extras_named_late`); None leaves it
/// as it is. Refreshed: the identity and identity confidence; the identity's review reasons (the plan's
/// identity_unknown and identity_ambiguous give way to the new identity's, and to the kind contradiction's
/// identity_ambiguous when a search identity is of the other kind than the plan's; the titles being kept, it adds no
/// title_ambiguous); the wanted languages (`wanted_languages` of the new identity's original language); and the
/// evidence (a sentence naming the new step, then the kind contradiction's). Pure: phase 2 runs it for
/// `job::Action::RefreshIdentity`, persists the refreshed plan and passes it to the next Decide
/// (`decision::DecisionInputs.plan`). Spec 8.1, 10.1. Def: PR #3 review (F6). Use: phase 2.
pub fn refresh_identity(plan: &Plan, lookups: &LookupInputs<'_>, settings: &Settings, scan: Option<&Disc>) -> Plan {
    let mut lookups = lookups.clone();
    match plan.identity.step {
        IdentityStep::Remembered => lookups.remembered = lookups.remembered.or(plan.identity.tmdb),
        IdentityStep::Reviewed => lookups.reviewed = lookups.reviewed.or(plan.identity.tmdb),
        _ => {}
    }
    let identity = identify(&lookups, plan.kind, &plan.evidence.runtime, settings);
    let mut sentences = plan.evidence.sentences.clone();
    sentences.push(format!(
        "{}step {}, confidence {:.2}",
        REFRESHED_IDENTITY,
        identity.step.as_str(),
        identity.confidence
    ));
    let kind_review = kind_disagreement(&identity, plan.kind, &mut sentences);
    let reviews = sorted_unique(
        plan.reviews
            .iter()
            .copied()
            .filter(|reason| !matches!(reason, ReviewReason::IdentityUnknown | ReviewReason::IdentityAmbiguous))
            .chain(identity.review)
            .chain(kind_review)
            .collect(),
    );
    let titles = scan.map_or_else(|| plan.titles.clone(), |disc| extras_named_late(plan, &lookups, disc));
    Plan {
        wanted: wanted_languages(identity.original_language.as_deref()),
        identity_confidence: identity.confidence,
        identity,
        titles,
        reviews,
        evidence: PlanEvidence { sentences, ..plan.evidence.clone() },
        ..plan.clone()
    }
}

/// The evidence sentence of a remembered decision that names no title (a show or a film remembered on a discard,
/// phase 4 design part 8.4): it gives the identity and the kind, and the titles are planned. Def: phase 4 pull
/// request 3.
pub const REMEMBERED_IDENTITY_ONLY: &str = "the remembered decision names the show only: the titles are planned";

/// The evidence sentence of a remembered decision whose list of titles only the rules chose, under answers that have
/// changed since (`Remembered::titles_apply`): it gives the identity and the kind, and the titles are planned. Def: the
/// what-to-keep design, plan 3.
const REMEMBERED_TITLES_OUTDATED: &str =
    "the titles of the earlier rip followed answers that have changed: the titles are planned";

/// The roles that replace the planned titles: the owner's Assign titles when it names any title, else the remembered
/// decision's titles the scan matches (`remembered::apply_titles`) when it matches every one of them that is not
/// Ignored; None when neither applies, None with `REMEMBERED_IDENTITY_ONLY` for a remembered decision that names no
/// title, and None with `REMEMBERED_TITLES_OUTDATED` for one whose list does not apply under `answers`. Spec 5, 11.
fn assigned_roles(
    inputs: &PlanInputs<'_>,
    answers: &Answers,
    sentences: &mut Vec<String>,
) -> Option<BTreeMap<u32, TitleRole>> {
    if let Some(overrides) = inputs.overrides.filter(|overrides| !overrides.titles.is_empty()) {
        sentences.push("the titles are the owner's Assign titles (spec 11): title confidence 1.00".to_string());
        return Some(overrides.titles.iter().map(|entry| (entry.title, entry.role.clone())).collect());
    }
    let remembered = inputs.remembered?;
    // Phase 4 design part 8.4: a remembered decision with no title gives the identity and the kind only.
    if remembered.titles.is_empty() {
        sentences.push(REMEMBERED_IDENTITY_ONLY.to_string());
        return None;
    }
    if !remembered.titles_apply(answers) {
        sentences.push(REMEMBERED_TITLES_OUTDATED.to_string());
        return None;
    }
    let roles = crate::remembered::apply_titles(remembered, inputs.disc);
    if roles.is_empty() {
        sentences.push("the remembered decision matches no title of this scan: the titles are planned".to_string());
        return None;
    }
    // Spec 5 "A remembered decision sets the confidence it covers to 1.00": one that does not match every title it keeps
    // does not cover this scan (taken whole it would leave the unmatched titles out of a Direct job, 8.8 "Limits of D1").
    let is_filed = |role: &TitleRole| !matches!(role, TitleRole::Ignored | TitleRole::Extra);
    let kept = remembered.titles.iter().filter(|title| is_filed(&title.role)).count();
    let matched = roles.values().filter(|role| is_filed(role)).count();
    if matched < kept {
        sentences.push(format!(
            "the remembered decision matches only {matched} of its {kept} titles: the titles are planned"
        ));
        return None;
    }
    sentences.push(format!(
        "the titles are the remembered decision's ({} titles matched, spec 5): title confidence 1.00",
        roles.len()
    ));
    Some(roles.into_iter().map(|(number, role)| (number, role.clone())).collect())
}

/// Spec 11's Assign titles as a feature for 8.4's `edition_names`: `Feature` is the theatrical or main cut (no edition),
/// `Cut { edition }` a feature with the owner's name, theatrical when `movie::is_theatrical` says the name names the
/// theatrical cut (Task 5's one test of "theatrical"); None for episodes, Ignored and Extra. The one copy of this
/// mapping: the re-plan's `assigned_entries` and the decision (`decision::decide` and its `job_features`) both call it,
/// so a job approved at the disposition gate is filed as a re-plan would plan it (Open point 32). Spec 11, 8.4. Def:
/// T13. Use: T13 (`decision::decide`, `job_features`, and Task 7's `assigned_entries` as Task 13 rewrites it).
pub(crate) fn assigned_feature(number: u32, role: &TitleRole) -> Option<Feature> {
    match role {
        TitleRole::Feature => Some(Feature {
            title: number,
            edition: None,
            theatrical: true,
            siblings: Vec::new(),
            unpicked: Vec::new(),
        }),
        TitleRole::Cut { edition } => Some(Feature {
            title: number,
            edition: Some(edition.clone()),
            theatrical: is_theatrical(Some(edition.as_str())),
            siblings: Vec::new(),
            unpicked: Vec::new(),
        }),
        TitleRole::Episodes { .. } | TitleRole::Ignored | TitleRole::Extra => None,
    }
}

/// The assigned titles as plan entries and the kind they make: features and cuts in title order with 8.4's edition names
/// (a Cut keeps the owner's name; a Feature is the theatrical or main cut), then episodes by (season, first episode); an
/// Ignored title or a title the scan lacks is left out, and so is an extra, which `plan_with` adds after them. Only
/// episodes make the disc TV, only features a movie; a mix, or nothing, keeps `planned_kind`.
fn assigned_entries(
    roles: &BTreeMap<u32, TitleRole>,
    disc: &Disc,
    library: &LibraryFacts,
    planned_kind: Kind,
    sentences: &mut Vec<String>,
) -> (Kind, Vec<Entry>) {
    let mut features = Vec::new();
    let mut episodes: Vec<(u32, Episode)> = Vec::new();
    for (&number, role) in roles {
        if !disc.titles.contains_key(&number) {
            sentences.push(format!("assigned title {number} is not in the scan and is left out"));
            continue;
        }
        match role {
            TitleRole::Feature | TitleRole::Cut { .. } => features.extend(assigned_feature(number, role)),
            TitleRole::Episodes { season, episodes: numbers } => episodes.push((
                number,
                Episode { season: Some(*season), episodes: numbers.clone(), name: None },
            )),
            TitleRole::Ignored => sentences.push(format!("title {number} is ignored")),
            TitleRole::Extra => sentences.push(format!("title {number} is an extra")),
        }
    }
    let kind = match (features.is_empty(), episodes.is_empty()) {
        (false, true) => Kind::Movie,
        (true, false) => Kind::Tv,
        _ => planned_kind,
    };
    let editions = movie::edition_names(&features, library);
    let mut entries: Vec<Entry> = features
        .iter()
        .zip(editions)
        .map(|(feature, edition)| Entry {
            title: feature.title,
            role: PlannedRole::Feature { edition, theatrical: feature.theatrical },
            suggested: false,
            remembered: true,
        })
        .collect();
    episodes.sort_by_key(|(title, episode)| episode_order(*title, episode));
    entries.extend(episodes.into_iter().map(|(title, episode)| Entry {
        title,
        role: PlannedRole::Episode(episode),
        suggested: false,
        remembered: true,
    }));
    (kind, entries)
}

/// `plan`'s refusal: a scan with no title.
const NO_TITLE: &str = "the scan lists no title, so there is nothing to plan";

/// The detail of the LabelRuleUnavailable note (8.3 rule 2; 10.2 ToolMissing: "a note records why").
const LABEL_RULE_UNAVAILABLE: &str =
    "MakeMKV did not report a Java runtime in use (no MSG:3344), so label rule 8.3.2 does not apply";

/// What the title rules planned (8.3 or 8.5), before any remembered or review decision.
enum Planned {
    Movie(MoviePlan),
    Tv(TvPlan),
}

/// A planned title before its key is fixed.
struct Entry {
    title: u32,
    role: PlannedRole,
    suggested: bool,
    remembered: bool,
}

/// The movie titles in feature order (database index order for rule 1, then each labelled cut it does not list (OR5); each
/// cut's lowest title number for rule 2; group order for rule 3) with 8.4's edition names over the library facts and the
/// planner's theatrical flag. Two or more structural titles, rivals or shorter versions, carry no edition name and are
/// not theatrical: rule 3 names no cut, and such a plan is held for review, where the owner names the cuts (8.4). With
/// `with_unpicked` (the candidate set, T34-R2) each feature is followed by its `unpicked` titles, each with the
/// feature's role.
fn movie_entries(found: &MoviePlan, library: &LibraryFacts, with_unpicked: bool) -> Vec<Entry> {
    let rivals = found.rule == TitleRule::Structure && found.features.len() >= 2;
    let editions =
        if rivals { vec![None; found.features.len()] } else { movie::edition_names(&found.features, library) };
    let mut entries = Vec::new();
    for (feature, edition) in found.features.iter().zip(editions) {
        let role = PlannedRole::Feature { edition, theatrical: feature.theatrical && !rivals };
        let others = if with_unpicked { feature.unpicked.as_slice() } else { &[] };
        for &title in std::iter::once(&feature.title).chain(others) {
            entries.push(Entry { title, role: role.clone(), suggested: false, remembered: false });
        }
    }
    entries
}

/// The episode titles ordered by (season, first episode), those without a season last in title order.
fn tv_entries(found: &TvPlan) -> Vec<Entry> {
    let mut episodes: Vec<&EpisodeTitle> = found.episodes.iter().collect();
    episodes.sort_by_key(|item| episode_order(item.title, &item.episode));
    episodes
        .into_iter()
        .map(|item| Entry {
            title: item.title,
            role: PlannedRole::Episode(item.episode.clone()),
            suggested: item.suggested,
            remembered: false,
        })
        .collect()
}

/// The sort key of an episode title: (season unknown, season, first episode, title number).
fn episode_order(title: u32, episode: &Episode) -> (bool, u32, u32, u32) {
    match episode.season {
        Some(season) => (false, season, episode.episodes.first().copied().unwrap_or(u32::MAX), title),
        None => (true, 0, 0, title),
    }
}

/// The planned titles with their keys (spec 5: the key's NN is the position in the plan) and the scan's facts.
fn planned_titles(disc: &Disc, entries: Vec<Entry>) -> Vec<PlannedTitle> {
    let mut titles = Vec::with_capacity(entries.len());
    add_titles(disc, &mut titles, entries);
    titles
}

/// Adds `entries` after the titles that are there, as `planned_titles` makes them.
fn add_titles(disc: &Disc, titles: &mut Vec<PlannedTitle>, entries: Vec<Entry>) {
    for entry in entries {
        if let Some(title) = disc.titles.get(&entry.title) {
            titles.push(PlannedTitle {
                key: title_key(titles.len(), title, disc.is_dvd),
                title: entry.title,
                role: entry.role,
                seconds: title.seconds,
                size: title.size,
                source_file: title.source_file.clone(),
                suggested: entry.suggested,
                remembered: entry.remembered,
            });
        }
    }
}

/// Spec 8.5 "A disc joins a session when its identity is confirmed": the show's session for the season of the first
/// planned episode that has one (`tv::find`), else a new one with the record's episode count for that season. With
/// `with_episodes` the planned episodes of that season are assigned under the fingerprint; without, the disc is only
/// recorded (spec 11 Set identity "attaches the disc to a season session": `tv::assign` with no pair). Nothing is
/// recorded without a fingerprint. None when no planned episode has a season.
fn join_session(
    sessions: &[SeasonSession],
    show: TmdbIdentity,
    record: Option<&TmdbRecord>,
    fingerprint: Option<&str>,
    titles: &[PlannedTitle],
    with_episodes: bool,
    sentences: &mut Vec<String>,
) -> Option<SeasonSession> {
    let episodes: Vec<(u32, &Episode)> = titles
        .iter()
        .filter_map(|planned| match &planned.role {
            PlannedRole::Episode(episode) => Some((planned.title, episode)),
            PlannedRole::Feature { .. } | PlannedRole::NotWanted | PlannedRole::Extra { .. } => None,
        })
        .collect();
    let season = episodes.iter().find_map(|(_, episode)| episode.season)?;
    let mut session = match tv::find(sessions, show.id, Some(season)) {
        Found::Session(found) => found.clone(),
        Found::SingleOpen(_) | Found::None | Found::Ambiguous => {
            let count = record.and_then(|record| record.season(season)).and_then(|listed| listed.episode_count);
            SeasonSession::new(show.id, season, count)
        }
    };
    if let Some(fingerprint) = fingerprint {
        let pairs: Vec<(u32, u32)> = if with_episodes {
            episodes
                .iter()
                .filter(|(_, episode)| episode.season == Some(season))
                .flat_map(|(title, episode)| episode.episodes.iter().map(move |number| (*number, *title)))
                .collect()
        } else {
            Vec::new()
        };
        tv::assign(&mut session, fingerprint, &pairs);
        sentences.push(if with_episodes {
            format!("the disc joins season session {} with {} episodes", session.file_name(), pairs.len())
        } else {
            format!("the disc is attached to season session {} until review assigns its episodes", session.file_name())
        });
    }
    Some(session)
}

/// Every title comment that is an 8.3 rule 2 label, in title order.
fn label_evidence(disc: &Disc) -> Vec<(u32, String)> {
    disc.titles
        .values()
        .filter_map(|title| {
            let comment = title.comment.as_deref()?;
            movie::parse_label(title.number, comment).map(|_| (title.number, comment.to_string()))
        })
        .collect()
}

/// The fingerprint and the disc ID the plan was made for, as sentences.
fn input_sentences(inputs: &PlanInputs<'_>) -> Vec<String> {
    let mut sentences = Vec::new();
    if let Some(fingerprint) = inputs.fingerprint {
        sentences.push(format!("fingerprint {fingerprint}"));
    }
    if let Some(disc_id) = inputs.disc_id {
        sentences.push(format!("disc ID {disc_id}"));
    }
    sentences
}

/// Which TheDiscDB record the titles were matched against, and how many matched; without a record, whether TheDiscDB
/// gave none or its lookup is pending (8.1 "the lookup is recorded as pending").
fn discdb_sentence(lookups: &LookupInputs<'_>, matched: usize) -> String {
    match (lookups.discdb_by_fingerprint, lookups.discdb_by_disc_id) {
        (Some(_), _) => format!("TheDiscDB's record by fingerprint is matched against the scan: {matched} titles match"),
        (None, Some(_)) => format!("TheDiscDB's record by disc ID is matched against the scan: {matched} titles match"),
        (None, None) if lookups.discdb_pending => {
            "the TheDiscDB lookup is pending: the titles are planned from the scan".to_string()
        }
        (None, None) => "TheDiscDB gave no record: the titles are planned from the scan".to_string(),
    }
}

/// The kind in a sentence.
fn kind_words(kind: Kind) -> &'static str {
    match kind {
        Kind::Movie => "a movie",
        Kind::Tv => "TV",
    }
}

/// Why the kind is what it is (phase 4 design part 10, 8.2, 8.3 rule 3.1).
fn kind_source_words(source: KindSource) -> &'static str {
    match source {
        KindSource::Owner => "the owner's identity gives the kind (phase 4 design, part 10)",
        KindSource::Discdb => "TheDiscDB states the kind",
        KindSource::TmdbMatch => "one TMDb match fits (phase 4 design, part 10)",
        KindSource::Structure => "three or more episode-length groups within 15% of each other",
        KindSource::SeasonMarker => "the disc's name has a season marker",
        KindSource::PlayAll => "a play-all title (8.3 rule 3.1)",
        KindSource::Default => "no TV evidence",
    }
}

/// `identity_ambiguous`, with a sentence, when a search identity (8.1 steps 4 and 5) is of the other kind than the
/// planned disc; None otherwise. The spec does not settle this case (left to the owner): the search's runtime check was
/// the result's own kind's, so nothing else would hold such a disc (D1). `plan` then also holds the planned titles at
/// 0.60 with title_ambiguous (8.8 "Limits of D1") unless assigned titles cover them; this
/// provisional rule is flagged for the owner with the first. Several plausible results (TmdbSeveral) of which
/// `identify` picked none (it narrows a mixed-kind list to the planned kind and picks none when every result is of the
/// other kind) contradict the plan the same way when every plausible result is of the other kind; a mixed-kind list does
/// not (its pick is of the planned kind, and 8.3 rule 4 remains the guard). A TheDiscDB, remembered or reviewed
/// identity is not checked: TheDiscDB states the kind (8.2), and the owner chose the other two.
fn kind_disagreement(identity: &Identity, planned_kind: Kind, sentences: &mut Vec<String>) -> Option<ReviewReason> {
    let kind_of = |tmdb: &TmdbIdentity| match tmdb.kind {
        TmdbKind::Movie => Kind::Movie,
        TmdbKind::Tv => Kind::Tv,
    };
    let other = match planned_kind {
        Kind::Movie => Kind::Tv,
        Kind::Tv => Kind::Movie,
    };
    let sentence = match (identity.step, identity.tmdb.as_ref()) {
        (IdentityStep::TmdbOne | IdentityStep::TmdbSeveral, Some(tmdb)) if kind_of(tmdb) == other => {
            format!("the TMDb identity is {} but the disc is planned as {}", kind_words(other), kind_words(planned_kind))
        }
        (IdentityStep::TmdbSeveral, None)
            if !identity.plausible.is_empty() && identity.plausible.iter().all(|tmdb| kind_of(tmdb) == other) =>
        {
            format!(
                "every plausible TMDb result is {} but the disc is planned as {}",
                kind_words(other),
                kind_words(planned_kind)
            )
        }
        _ => return None,
    };
    sentences.push(sentence);
    Some(ReviewReason::IdentityAmbiguous)
}

/// The mode `mode` gives, as a sentence (6.2, 6.3, 8.8; design part 8.1). At or above the threshold
/// `title confidence 0.90: Direct mode (6.2)`; below it, a TV plan with titles names the TV disc, and any other plan
/// names its candidate titles and the limit `settings.direct_candidates_max`.
fn mode_sentence(kind: Kind, title_confidence: f64, candidates: usize, settings: &Settings) -> String {
    let planned = mode(kind, title_confidence, candidates, settings);
    if title_confidence >= settings.auto_threshold {
        return format!("title confidence {title_confidence:.2}: Direct mode (6.2)");
    }
    if kind == Kind::Tv && planned == Mode::Direct {
        return format!("title confidence {title_confidence:.2}, a TV disc: Direct mode for every planned title (8.8)");
    }
    let count = match candidates {
        1 => "1 candidate title".to_string(),
        n => format!("{n} candidate titles"),
    };
    let clause = match planned {
        Mode::Direct => "Direct mode for all of them (8.8)",
        Mode::Copy => "whole-disc copy mode (6.3)",
    };
    format!("title confidence {title_confidence:.2}, {count} (limit {}): {clause}", settings.direct_candidates_max)
}

/// Spec 7 "Space checks": 5% over the planned titles' sizes before a Direct rip. Def: T7. Use: phase 2.
pub const DIRECT_SPACE_MARGIN: f64 = 0.05;
/// Spec 7 "Space checks": 2% over the disc size before a whole-disc copy. Def: T7. Use: phase 2.
pub const COPY_SPACE_MARGIN: f64 = 0.02;
/// Spec 7 "Space checks": 5% over the files to be written before extraction or remux. Def: T7. Use: phase 2.
pub const WRITE_SPACE_MARGIN: f64 = 0.05;

/// Bytes needed on staging for the plan's mode: Direct, the sum of `PlannedTitle.size` (a title without a size counts 0)
/// times 1.05, without the extras, which are ripped one at a time after the others; Copy, `disc_size` times 1.02;
/// rounded up. When staging and a library share a volume the engine adds the needs (spec 7); that is phase 2's. Def:
/// T7. Use: phase 2.
pub fn staging_bytes_needed(plan: &Plan, disc_size: u64) -> u64 {
    match plan.mode {
        Mode::Direct => {
            let main = plan.titles.iter().filter(|title| !title.role.is_extra());
            let planned = main.map(|title| title.size.unwrap_or(0)).fold(0u64, u64::saturating_add);
            with_margin(planned, DIRECT_SPACE_MARGIN)
        }
        Mode::Copy => with_margin(disc_size, COPY_SPACE_MARGIN),
    }
}

/// `bytes` times 1.05, rounded up (before extraction or remux). Def: T7. Use: phase 2.
pub fn write_bytes_needed(bytes: u64) -> u64 {
    with_margin(bytes, WRITE_SPACE_MARGIN)
}

/// `bytes` plus `margin` (a whole percentage: 0.05 is 5%), rounded up to the next byte in integer arithmetic so no
/// size loses a byte to floating point; at most u64::MAX.
fn with_margin(bytes: u64, margin: f64) -> u64 {
    let percent = (margin * 100.0).round() as u128;
    let needed = (u128::from(bytes) * (100 + percent)).div_ceil(100);
    u64::try_from(needed).unwrap_or(u64::MAX)
}

/// The inputs the tests of `plan::kind`, `plan::movie` and this file share: the nine pinned TheDiscDB logs, their
/// live answers, and the streams synthetic scans are built from. Test builds only; nothing here reads the evidence
/// clone.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::fs;
    use std::path::Path;

    use crate::disc::{disc, Disc};
    use crate::lookup::discdb::{parse_dischash, DiscDbRecord};
    use crate::robot::parse;

    pub(crate) const JOHN_WICK_UHD: &str = "thediscdb/movie/John Wick (2014)/4k-ultra-hd--blu-ray/disc01.txt";
    pub(crate) const JOHN_WICK_BLU_RAY: &str = "thediscdb/movie/John Wick (2014)/4k-ultra-hd--blu-ray/disc02.txt";
    pub(crate) const KNOWING: &str = "thediscdb/movie/Knowing (2009)/2010-dvd/disc01.txt";
    pub(crate) const SMILE: &str = "thediscdb/movie/Smile (2022)/2022-4k/disc01.txt";
    pub(crate) const EXPENDABLES: &str =
        "thediscdb/movie/The Expendables 3 (2014)/the-expendables-3-film-collection/disc01.txt";
    pub(crate) const CHERNOBYL_1: &str = "thediscdb/series/Chernobyl (2019)/2020-4k-US/disc01.txt";
    pub(crate) const CHERNOBYL_1_PINNED_JSON: &str = "thediscdb/series/Chernobyl (2019)/2020-4k-US/disc01.json";
    pub(crate) const CHERNOBYL_2: &str = "thediscdb/series/Chernobyl (2019)/2020-4k-US/disc02.txt";
    pub(crate) const FIREFLY_1: &str = "thediscdb/series/Firefly (2002)/2003-dvd-the-complete-series/disc01.txt";
    pub(crate) const FIREFLY_2: &str = "thediscdb/series/Firefly (2002)/2003-dvd-the-complete-series/disc02.txt";

    /// The `dischash` answers of `corpus/thediscdb-api` for the logs above (their `ContentHash`).
    pub(crate) const JOHN_WICK_UHD_API: &str = "76E63EBB5B66F73B0C37BFAB59B8ABA5";
    pub(crate) const EXPENDABLES_API: &str = "545411B47060B18FD7F8D94599F24708";
    pub(crate) const SMILE_API: &str = "E826F0C64B04079EA83094AC046E8709";
    pub(crate) const KNOWING_API: &str = "631BD77872C157D7C436E6F48F06A478";
    pub(crate) const CHERNOBYL_1_API: &str = "D11592C9B2D252937C22EDF01DBD1E05";
    pub(crate) const CHERNOBYL_2_API: &str = "59796E40C7ABE16ACD9B259E732D392B";
    pub(crate) const FIREFLY_1_API: &str = "5A961BC67EB34171F24852D3A7688020";
    pub(crate) const JOHN_WICK_BLU_RAY_API: &str = "BB9E6C963A4E2EAAB46C748CD4C00B69";
    pub(crate) const FIREFLY_2_API: &str = "294A3E64C457A1BC9A0833335C090568";

    /// CINFO 1 of a Blu-ray and of a DVD.
    pub(crate) const BLURAY: &[(u32, &str)] = &[(1, "Blu-ray disc")];
    pub(crate) const DVD: &[(u32, &str)] = &[(1, "DVD disc")];
    /// Streams as MakeMKV reports them (attributes 1, 3, 5, 6, 7, 14), for synthetic titles.
    pub(crate) const VIDEO: &[(u32, &str)] =
        &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1")];
    pub(crate) const DVD_VIDEO: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG2"), (6, "Mpeg2"), (7, "Mpeg2")];
    pub(crate) const ENG_AC3: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6")];
    /// English stereo Dolby Digital: `ENG_AC3` with two channels.
    pub(crate) const ENG_AC3_2CH: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];
    pub(crate) const SPA_AC3: &[(u32, &str)] =
        &[(1, "Audio"), (3, "spa"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6")];
    pub(crate) const FRA_AC3: &[(u32, &str)] =
        &[(1, "Audio"), (3, "fra"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6")];
    pub(crate) const JPN_AC3: &[(u32, &str)] =
        &[(1, "Audio"), (3, "jpn"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];
    pub(crate) const ENG_PGS: &[(u32, &str)] =
        &[(1, "Subtitles"), (3, "eng"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];

    /// A file under `corpus/`, read whole (the logs are UTF-8; any stray byte is replaced, as the parser's callers do).
    pub(crate) fn corpus_text(relative: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus").join(relative);
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The typed disc of a robot log's text.
    pub(crate) fn disc_of(text: &str) -> Disc {
        disc(&parse(text)).expect("the scan builds a typed disc")
    }

    /// The typed disc of one pinned log.
    pub(crate) fn pinned(relative: &str) -> Disc {
        disc_of(&corpus_text(relative))
    }

    /// The `dischash` answer `corpus/thediscdb-api/dischash-<hash>.json`, which must be a hit.
    pub(crate) fn api_record(hash: &str) -> DiscDbRecord {
        let name = format!("thediscdb-api/dischash-{hash}.json");
        parse_dischash(&corpus_text(&name), &name).expect("the answer parses").expect("the answer is a hit")
    }

    /// A pinned `discNN.json` (the data repository's form, without `media`).
    pub(crate) fn pinned_record(relative: &str) -> DiscDbRecord {
        serde_json::from_str(&corpus_text(relative)).expect("the pinned record parses")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::Disc;

    #[test]
    fn direct_mode_needs_the_auto_threshold() {
        // A film of one candidate with no direct rip below the threshold: only the threshold decides.
        let settings = Settings { direct_candidates_max: 0, ..Settings::default() };
        assert_eq!(mode(Kind::Movie, 0.98, 1, &settings), Mode::Direct);
        assert_eq!(mode(Kind::Movie, 0.85, 1, &settings), Mode::Direct);
        assert_eq!(mode(Kind::Movie, 0.84, 1, &settings), Mode::Copy);
        assert_eq!(mode(Kind::Movie, 0.60, 1, &settings), Mode::Copy);
    }

    #[test]
    fn a_higher_auto_threshold_sends_a_0_85_plan_to_copy_mode() {
        let settings = Settings { auto_threshold: 0.90, direct_candidates_max: 0, ..Settings::default() };
        assert_eq!(mode(Kind::Movie, 0.85, 1, &settings), Mode::Copy);
        assert_eq!(mode(Kind::Movie, 0.90, 1, &settings), Mode::Direct);
        assert_eq!(mode(Kind::Movie, 0.98, 1, &settings), Mode::Direct);
    }

    #[test]
    fn the_mode_rule_follows_design_part_8_1() {
        let settings = Settings::default();
        assert_eq!(settings.direct_candidates_max, 4);
        assert_eq!(mode(Kind::Movie, 0.85, 1, &settings), Mode::Direct);
        assert_eq!(mode(Kind::Movie, 0.60, 1, &settings), Mode::Direct);
        assert_eq!(mode(Kind::Movie, 0.60, 4, &settings), Mode::Direct);
        assert_eq!(mode(Kind::Movie, 0.60, 5, &settings), Mode::Copy);
        assert_eq!(mode(Kind::Movie, 0.60, 0, &settings), Mode::Copy);
        assert_eq!(mode(Kind::Tv, 0.60, 9, &settings), Mode::Direct);
        assert_eq!(mode(Kind::Tv, 0.60, 0, &settings), Mode::Copy);
        let none = Settings { direct_candidates_max: 0, ..Settings::default() };
        assert_eq!(mode(Kind::Movie, 0.60, 1, &none), Mode::Copy);
        assert_eq!(mode(Kind::Movie, 0.85, 1, &none), Mode::Direct);
    }

    #[test]
    fn modes_spell_themselves_as_the_spec_does() {
        assert_eq!(Mode::ALL.map(Mode::as_str), ["direct", "copy"]);
        for mode in Mode::ALL {
            assert_eq!(serde_json::to_string(&mode).unwrap(), format!("\"{}\"", mode.as_str()));
            assert_eq!(mode.as_str().parse::<Mode>(), Ok(mode));
        }
        assert!("Direct".parse::<Mode>().is_err());
    }

    #[test]
    fn the_plan_module_reexports_the_kind_types() {
        // Chiefly a compile check: `plan::Group`, `plan::KindSource` and `plan::Kind` must be the kind module's items (the
        // function pointer type-checks only when `plan::Group` is `kind::Group`); the serde spellings are then read through
        // the re-exported paths.
        let _: fn(&Disc, &[u32]) -> Vec<Group> = kind::groups;
        assert_eq!(serde_json::to_string(&KindSource::PlayAll).unwrap(), "\"play_all\"");
        assert_eq!(serde_json::to_string(&Kind::Tv).unwrap(), "\"tv\"");
    }

    use super::fixtures::*;
    use crate::testsupport::scan_text;

    #[test]
    fn title_key_on_a_blu_ray_is_the_plan_position_and_the_source_file_stem() {
        let disc = pinned(JOHN_WICK_UHD);
        let playlist = disc.title(0).unwrap();
        let clip = disc.title(8).unwrap();
        assert_eq!(playlist.source_file.as_deref(), Some("00001.mpls"));
        assert_eq!(clip.source_file.as_deref(), Some("00001.m2ts"));
        assert_eq!(title_key(0, playlist, false), "t00-00001");
        assert_eq!(title_key(1, clip, false), "t01-00001");
        assert_eq!(title_key(12, playlist, false), "t12-00001");
        assert_eq!(title_key(100, playlist, false), "t100-00001");
        let expendables = pinned(EXPENDABLES);
        assert_eq!(title_key(0, expendables.title(41).unwrap(), false), "t00-00756");
    }

    #[test]
    fn title_key_on_a_dvd_is_the_plan_position_and_attribute_24_as_written() {
        let knowing = pinned(KNOWING);
        let title = knowing.title(0).unwrap();
        assert_eq!((title.dvd_title.as_deref(), title.source_file.as_deref()), (Some("01"), None));
        assert_eq!(title_key(0, title, true), "t00-title01");
        // Firefly disc 2's scan title 5 is DVD title 11: the key names the DVD title, not the scan's number.
        let firefly = pinned(FIREFLY_2);
        assert_eq!(title_key(3, firefly.title(5).unwrap(), true), "t03-title11");
    }

    #[test]
    fn a_title_without_its_source_is_keyed_by_its_scan_number() {
        let blu_ray = disc_of(&scan_text(BLURAY, &[(7, &[(9, "0:10:00")], &[(0, VIDEO)])]));
        assert_eq!(title_key(2, blu_ray.title(7).unwrap(), false), "t02-title07");
        let dvd = disc_of(&scan_text(DVD, &[(3, &[(9, "0:10:00")], &[(0, DVD_VIDEO)])]));
        assert_eq!(title_key(0, dvd.title(3).unwrap(), true), "t00-title03");
    }

    use crate::decision::{decide, DecisionInputs};
    use crate::fingerprint::{content_hash, hashed_files};
    use crate::keep::{todays_answers, Cuts, Keep, KeepOrLeave, Language, SoundLanguages};
    use crate::lookup::name::disc_name;
    use crate::lookup::tmdb::{parse_movie, parse_search, parse_tv, TmdbSearch};
    use crate::lookup::IdentityStep;
    use crate::plan::guards::ShortFilm;
    use crate::testsupport::{scan_text_with_messages, search_json, tmdb_movie_json, tmdb_tv_json};
    use crate::tracks::audio::AudioFacts;
    use crate::tracks::subtitle::SubtitleFacts;
    use serde_json::json;
    use std::collections::BTreeMap;

    /// Plan inputs with no fingerprint, no disc ID, nothing remembered or reviewed and no season session.
    fn inputs<'a>(
        disc: &'a Disc,
        lookups: LookupInputs<'a>,
        settings: &'a Settings,
        library: &'a LibraryFacts,
    ) -> PlanInputs<'a> {
        PlanInputs {
            disc,
            fingerprint: None,
            disc_id: None,
            lookups,
            remembered: None,
            overrides: None,
            earlier: None,
            sessions: &[],
            library,
            settings,
        }
    }

    /// `plan` of inputs whose disc has titles.
    fn run(inputs: &PlanInputs<'_>) -> Plan {
        plan(inputs).expect("the disc has titles")
    }

    /// One pinned log with what `lazymkv-dev plan` reads for it (Open point 26): the typed disc, the fingerprint of its
    /// HSH lines, the disc name from its volume label (a pinned log has no bdmt file), and the `dischash` answer of
    /// `corpus/thediscdb-api` that the fingerprint names.
    struct PinnedLog {
        disc: Disc,
        fingerprint: String,
        record: DiscDbRecord,
        name: Option<DiscName>,
    }

    fn pinned_log(log: &str, hash: &str) -> PinnedLog {
        let text = corpus_text(log);
        let fingerprint = content_hash(&hashed_files(&text)).expect("the log lists the disc's files");
        assert_eq!(fingerprint, hash, "{log}: its fingerprint names its TheDiscDB answer");
        let disc = disc_of(&text);
        let name = disc_name(None, disc.volume_label.as_deref());
        PinnedLog { record: api_record(&fingerprint), disc, fingerprint, name }
    }

    impl PinnedLog {
        /// The lookups `plan_doc` gives a pinned log: the disc name and TheDiscDB by fingerprint, no TMDb answer.
        fn lookups(&self) -> LookupInputs<'_> {
            LookupInputs { name: self.name.as_ref(), discdb_by_fingerprint: Some(&self.record), ..LookupInputs::default() }
        }

        /// The disc name only, as if TheDiscDB did not know the disc.
        fn name_only(&self) -> LookupInputs<'_> {
            LookupInputs { name: self.name.as_ref(), ..LookupInputs::default() }
        }

        /// The plan with the fingerprint, the default settings, no library facts and no season session.
        fn plan(&self) -> Plan {
            let settings = Settings::default();
            let library = LibraryFacts::default();
            let mut planned = inputs(&self.disc, self.lookups(), &settings, &library);
            planned.fingerprint = Some(self.fingerprint.as_str());
            run(&planned)
        }
    }

    /// A planned title as the planner writes it from the scan, neither suggested nor remembered.
    fn planned(key: &str, title: u32, role: PlannedRole, seconds: u32, size: u64, source_file: Option<&str>) -> PlannedTitle {
        PlannedTitle {
            key: key.to_string(),
            title,
            role,
            seconds: Some(seconds),
            size: Some(size),
            source_file: source_file.map(str::to_string),
            suggested: false,
            remembered: false,
        }
    }

    /// A planned feature: theatrical when it has no edition or its edition names the theatrical cut (Task 5's
    /// `is_theatrical`), as the planner flags a theatrical or main cut.
    fn feature(edition: Option<&str>) -> PlannedRole {
        PlannedRole::Feature { edition: edition.map(str::to_string), theatrical: edition.is_none() || is_theatrical(edition) }
    }

    /// A planned feature the planner did not flag theatrical (an unnamed cut, a structural rival, a named cut).
    fn cut(edition: Option<&str>) -> PlannedRole {
        PlannedRole::Feature { edition: edition.map(str::to_string), theatrical: false }
    }

    fn episode(season: Option<u32>, episodes: &[u32], name: Option<&str>) -> PlannedRole {
        PlannedRole::Episode(Episode { season, episodes: episodes.to_vec(), name: name.map(str::to_string) })
    }

    fn movie_id(id: i64) -> TmdbIdentity {
        TmdbIdentity { kind: TmdbKind::Movie, id }
    }

    fn show_id(id: i64) -> TmdbIdentity {
        TmdbIdentity { kind: TmdbKind::Tv, id }
    }

    /// 8.1 step 3, which every pinned log reaches: TheDiscDB by fingerprint at 0.95 with its TMDb ID, title and year.
    fn assert_discdb_one(plan: &Plan, tmdb: TmdbIdentity, title: &str, year: i32) {
        assert_eq!(plan.identity.step, IdentityStep::DiscdbOne);
        assert_eq!((plan.identity.confidence, plan.identity_confidence), (0.95, 0.95));
        assert_eq!(plan.identity.tmdb, Some(tmdb));
        assert_eq!((plan.identity.title.as_deref(), plan.identity.year), (Some(title), Some(year)));
        assert_eq!(plan.identity.review, None);
        assert!(!plan.identity.lookup_pending);
    }

    /// One synthetic Blu-ray title: number, duration (attribute 9), chapters (8), playlist (16), segment map (26), size
    /// (11; "" leaves it out), comment (49; "" leaves it out), and its audio streams after one video stream.
    struct Made<'a> {
        number: u32,
        duration: &'a str,
        chapters: &'a str,
        playlist: &'a str,
        segments: &'a str,
        size: &'a str,
        comment: &'a str,
        audio: &'a [&'a [(u32, &'a str)]],
    }

    fn made<'a>(
        number: u32,
        duration: &'a str,
        chapters: &'a str,
        playlist: &'a str,
        segments: &'a str,
        size: &'a str,
        comment: &'a str,
        audio: &'a [&'a [(u32, &'a str)]],
    ) -> Made<'a> {
        Made { number, duration, chapters, playlist, segments, size, comment, audio }
    }

    /// English audio, and English then Spanish audio (Dolby Digital 5.1 each).
    const ENG: &[&[(u32, &str)]] = &[ENG_AC3];
    const ENG_SPA: &[&[(u32, &str)]] = &[ENG_AC3, SPA_AC3];

    /// A Blu-ray scan of `titles` named `label` (CINFO 2 and 32), with MakeMKV 1.18.2's banner and, when `java`, MSG:3344.
    fn made_disc(java: bool, label: &str, titles: &[Made<'_>]) -> Disc {
        let attrs: Vec<Vec<(u32, &str)>> = titles
            .iter()
            .map(|made| {
                let mut list = vec![(8, made.chapters), (9, made.duration), (16, made.playlist), (26, made.segments)];
                if !made.size.is_empty() {
                    list.push((11, made.size));
                }
                if !made.comment.is_empty() {
                    list.push((49, made.comment));
                }
                list
            })
            .collect();
        let streams: Vec<Vec<(u32, &[(u32, &str)])>> = titles
            .iter()
            .map(|made| {
                let mut list: Vec<(u32, &[(u32, &str)])> = vec![(0, VIDEO)];
                for (index, audio) in made.audio.iter().enumerate() {
                    list.push((index as u32 + 1, *audio));
                }
                list
            })
            .collect();
        let rows: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = titles
            .iter()
            .zip(attrs.iter().zip(&streams))
            .map(|(made, (attrs, streams))| (made.number, attrs.as_slice(), streams.as_slice()))
            .collect();
        let cinfo = [(1, "Blu-ray disc"), (2, label), (32, label)];
        disc_of(&scan_text_with_messages("1.18.2", java, &cinfo, &rows))
    }

    /// A Java disc with two variants of one cut, 100 minutes each: title 1 `FPL_MainFeature` with English audio, title 2
    /// `FPL_MainFeature_SPA` with English and Spanish audio (the shape of 8.3 rule 2's dub variants).
    fn orphanage() -> Disc {
        made_disc(
            true,
            "THE_ORPHANAGE",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "2", "31000000000", "FPL_MainFeature_SPA", ENG_SPA),
            ],
        )
    }

    /// TMDb's `/search/multi` answer for the orphanage disc's name (a synthetic answer of TMDb's documented shape).
    fn orphanage_search() -> TmdbSearch {
        let text = search_json(&[("movie", 6537, "The Orphanage", "El orfanato", "2007-05-20")]);
        parse_search(&text, "search.json").unwrap()
    }

    /// TMDb's `/movie/6537` answer with this original language and runtime (synthetic, TMDb's documented shape).
    fn orphanage_record(original_language: &str, runtime: Option<u32>) -> TmdbRecord {
        let text = tmdb_movie_json(6537, "The Orphanage", "El orfanato", "2007-05-20", original_language, runtime);
        parse_movie(&text, "movie.json").unwrap()
    }

    /// Lookups with the disc name, a TMDb search and maybe the record fetched for its one plausible result.
    fn searched<'a>(name: Option<&'a DiscName>, search: &'a TmdbSearch, record: Option<&'a TmdbRecord>) -> LookupInputs<'a> {
        LookupInputs { name, search: Some(search), record, ..LookupInputs::default() }
    }

    /// Two rival features without Java, 50 and 47 minutes, with segment maps that share nothing (8.3 rule 3.7).
    fn two_rivals() -> Disc {
        made_disc(
            false,
            "TWO_RIVALS",
            &[
                made(1, "0:50:00", "8", "00001.mpls", "1", "4000000000", "", ENG),
                made(2, "0:47:00", "8", "00002.mpls", "2", "3000000000", "", ENG),
            ],
        )
    }

    /// Three episode-length titles of 22:00, 22:30 and 23:00 (segments 1, 2, 3) and, when asked, the play-all title 4
    /// (segments 1,2,3, 1:07:30).
    fn episodes_disc(label: &str, with_play_all: bool) -> Disc {
        let mut titles = vec![
            made(1, "0:22:00", "5", "00001.mpls", "1", "4000000000", "", ENG),
            made(2, "0:22:30", "5", "00002.mpls", "2", "4100000000", "", ENG),
            made(3, "0:23:00", "5", "00003.mpls", "3", "4200000000", "", ENG),
        ];
        if with_play_all {
            titles.push(made(4, "1:07:30", "15", "00004.mpls", "1,2,3", "12300000000", "", ENG));
        }
        made_disc(false, label, &titles)
    }

    /// The episodes disc's planned title `title` (1 to 3) as an 8.5 suggestion.
    fn suggested(key: &str, title: u32, season: Option<u32>, episodes: &[u32], name: Option<&str>) -> PlannedTitle {
        let (seconds, size) = match title {
            1 => (1320, 4_000_000_000),
            2 => (1350, 4_100_000_000),
            _ => (1380, 4_200_000_000),
        };
        let playlist = format!("{title:05}.mpls");
        PlannedTitle {
            suggested: true,
            ..planned(key, title, episode(season, episodes, name), seconds, size, Some(playlist.as_str()))
        }
    }

    /// TMDb's `/search/multi` answer for the episodes disc's cleaned name "SHOW" (synthetic, TMDb's shape).
    fn show_search() -> TmdbSearch {
        parse_search(&search_json(&[("tv", 99, "Show", "Show", "2010-01-01")]), "search.json").unwrap()
    }

    /// TMDb's `/tv/99` with one season expanded: six episodes of 22 or 23 minutes (synthetic, TMDb's shape).
    fn show_record(season: u32) -> TmdbRecord {
        let episodes: &[(u32, &str, Option<u32>)] = &[
            (1, "One", Some(22)),
            (2, "Two", Some(22)),
            (3, "Three", Some(23)),
            (4, "Four", Some(22)),
            (5, "Five", Some(23)),
            (6, "Six", Some(22)),
        ];
        parse_tv(&tmdb_tv_json(99, "Show", "2010-01-01", "en", &[(season, episodes)]), "tv.json").unwrap()
    }

    /// Episode `episode` of a season session, assigned from scan title `title` of the disc `fingerprint`.
    fn assigned_episode(episode: u32, fingerprint: &str, title: u32) -> tv::AssignedEpisode {
        tv::AssignedEpisode { episode, fingerprint: fingerprint.to_string(), title }
    }

    /// A season session with these (episode, title) pairs assigned from `fingerprint`.
    fn session_with(show: i64, season: u32, count: Option<u32>, fingerprint: &str, pairs: &[(u32, u32)]) -> SeasonSession {
        let mut session = SeasonSession::new(show, season, count);
        tv::assign(&mut session, fingerprint, pairs);
        session
    }

    #[test]
    fn john_wick_uhd_plans_its_main_movie_playlist_not_its_clip() {
        let plan = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API).plan();
        assert_discdb_one(&plan, movie_id(245891), "John Wick", 2014);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.titles, vec![planned("t00-00001", 0, feature(None), 6073, 67_757_930_496, Some("00001.mpls"))]);
        // Title 8 is the playlist's clip (00001.m2ts): the same segment map and duration, but not TheDiscDB's main movie.
        assert!(plan.evidence.groups.iter().any(|group| group.titles == vec![0, 8]));
        assert!(plan.evidence.discdb_matches.contains(&DiscDbMatch { discdb_index: 0, title: 0 }));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Database));
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(plan.notes, Vec::<Noted>::new());
        assert_eq!(plan.wanted, wanted_languages(None));
        assert_eq!(plan.session, None);
    }

    #[test]
    fn john_wick_blu_ray_plans_title_0() {
        let plan = pinned_log(JOHN_WICK_BLU_RAY, JOHN_WICK_BLU_RAY_API).plan();
        assert_discdb_one(&plan, movie_id(245891), "John Wick", 2014);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.titles, vec![planned("t00-00001", 0, feature(None), 6073, 25_234_495_488, Some("00001.mpls"))]);
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(plan.notes, Vec::<Noted>::new());
        assert_eq!(plan.session, None);
    }

    #[test]
    fn expendables_3_plans_its_main_movie_as_the_unrated_cut() {
        let plan = pinned_log(EXPENDABLES, EXPENDABLES_API).plan();
        assert_discdb_one(&plan, movie_id(138103), "The Expendables 3", 2014);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        // Open point 5: TheDiscDB's item title names no edition, so the label table names it (FPL_MainFeature_UR). OR5:
        // title 54 (FPL_MainFeature_R) is a labelled cut TheDiscDB does not list, planned beside it as an unnamed cut.
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00756", 41, feature(Some("Unrated Cut")), 7891, 28_831_358_976, Some("00756.mpls")),
                planned("t01-00820", 54, cut(None), 7587, 27_736_528_896, Some("00820.mpls")),
            ]
        );
        assert_eq!(
            plan.evidence.labels,
            vec![(41, "FPL_MainFeature_UR".to_string()), (54, "FPL_MainFeature_R".to_string())]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::UnnamedCut]);
        // MakeMKV reported Java (MSG:3344), and rule 1 chose anyway: no label-rule note, only the unlisted cut's.
        assert_eq!(
            plan.notes,
            vec![Noted {
                note: Note::UnlistedLabelCut,
                stream: None,
                detail: "title 54's label FPL_MainFeature_R names a cut TheDiscDB does not list as a main movie"
                    .to_string(),
            }]
        );
    }

    #[test]
    fn smile_plans_its_main_movie_without_an_edition_name() {
        let plan = pinned_log(SMILE, SMILE_API).plan();
        assert_discdb_one(&plan, movie_id(882598), "Smile", 2022);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        // Its label FPL_MainFeature reads "Theatrical Cut", which 8.4 leaves off a film's only cut.
        assert_eq!(plan.titles, vec![planned("t00-00040", 14, feature(None), 6937, 79_673_339_904, Some("00040.mpls"))]);
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(plan.notes, Vec::<Noted>::new());
    }

    #[test]
    fn knowing_dvd_plans_title_0_keyed_by_attribute_24() {
        let plan = pinned_log(KNOWING, KNOWING_API).plan();
        assert_discdb_one(&plan, movie_id(13811), "Knowing", 2009);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.titles, vec![planned("t00-title01", 0, feature(None), 7274, 7_098_400_768, None)]);
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(plan.notes, Vec::<Noted>::new());
    }

    #[test]
    fn chernobyl_disc_1_plans_three_episodes_in_episode_order_and_starts_a_session() {
        let log = pinned_log(CHERNOBYL_1, CHERNOBYL_1_API);
        let plan = log.plan();
        assert_discdb_one(&plan, show_id(87108), "Chernobyl", 2019);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Discdb));
        // TheDiscDB lists E01, E03, E02 (index order); the plan files them in episode order. Play-all title 6 is dropped.
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00801", 1, episode(Some(1), &[1], Some("1.23.45")), 3534, 28_652_482_560, Some("00801.mpls")),
                planned("t01-00802", 8, episode(Some(1), &[2], Some("Please Remain Calm")), 3896, 31_796_779_008, Some("00802.mpls")),
                planned("t02-00803", 7, episode(Some(1), &[3], Some("Open Wide O Earth")), 3707, 30_230_642_688, Some("00803.mpls")),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(plan.evidence.title_rule, None);
        let name = plan.evidence.name.as_ref().expect("the volume label names the disc");
        assert_eq!((name.raw.as_str(), name.disc, name.season), ("CHERNOBYL_D1", Some(1), None));
        let fingerprint = log.fingerprint.clone();
        assert_eq!(
            plan.session,
            Some(SeasonSession {
                show_id: 87108,
                season: 1,
                discs: vec![fingerprint.clone()],
                assigned: vec![
                    assigned_episode(1, &fingerprint, 1),
                    assigned_episode(2, &fingerprint, 8),
                    assigned_episode(3, &fingerprint, 7),
                ],
                episode_count: None,
                closed: false,
            })
        );
    }

    #[test]
    fn chernobyl_disc_2_plans_episodes_4_and_5() {
        let log = pinned_log(CHERNOBYL_2, CHERNOBYL_2_API);
        let plan = log.plan();
        assert_discdb_one(&plan, show_id(87108), "Chernobyl", 2019);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Discdb));
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00801", 6, episode(Some(1), &[4], Some("The Happiness of All Mankind")), 3899, 28_075_038_720, Some("00801.mpls")),
                planned("t01-00802", 8, episode(Some(1), &[5], Some("Vichnaya Pamyat")), 4293, 31_053_785_088, Some("00802.mpls")),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        let session = plan.session.expect("a mapped disc with a show identity joins its season");
        assert_eq!(
            session.assigned,
            vec![assigned_episode(4, &log.fingerprint, 6), assigned_episode(5, &log.fingerprint, 8)]
        );
    }

    #[test]
    fn firefly_disc_1_plans_three_episodes_by_dvd_title_number() {
        let log = pinned_log(FIREFLY_1, FIREFLY_1_API);
        let plan = log.plan();
        assert_discdb_one(&plan, show_id(1437), "Firefly", 2002);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Discdb));
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-title01", 0, episode(Some(1), &[1], Some("Serenity")), 5186, 3_971_414_016, None),
                planned("t01-title02", 1, episode(Some(1), &[2], Some("The Train Job")), 2554, 1_956_683_776, None),
                planned("t02-title03", 2, episode(Some(1), &[3], Some("Bushwhacked")), 2627, 1_925_113_856, None),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        let session = plan.session.expect("a mapped disc with a show identity joins its season");
        assert_eq!((session.show_id, session.season, session.file_name()), (1437, 1, "1437-s01.json".to_string()));
        assert_eq!(
            session.assigned.iter().map(|entry| entry.episode).collect::<Vec<u32>>(),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn firefly_disc_2_plans_episodes_4_to_7() {
        let plan = pinned_log(FIREFLY_2, FIREFLY_2_API).plan();
        assert_discdb_one(&plan, show_id(1437), "Firefly", 2002);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Discdb));
        // Scan title 5 is DVD title 11 (Review Focus 1): its key names attribute 24.
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-title01", 0, episode(Some(1), &[4], Some("Shindig")), 2631, 1_987_276_800, None),
                planned("t01-title02", 1, episode(Some(1), &[5], Some("Safe")), 2559, 1_906_104_320, None),
                planned("t02-title03", 2, episode(Some(1), &[6], Some("Our Mrs. Reynolds")), 2629, 2_013_861_888, None),
                planned("t03-title11", 5, episode(Some(1), &[7], Some("Jaynestown")), 2628, 1_966_837_760, None),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
    }

    #[test]
    fn without_thediscdb_a_blu_ray_without_java_is_planned_by_structure_with_the_label_rule_note() {
        let log = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&log.disc, log.name_only(), &settings, &library));
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Nothing, 0.0));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        // 8.3 rule 3: one group of feature length, `1` (titles 0 and 8); title 0 has the chapters (rule 3.4).
        assert_eq!(plan.titles, vec![planned("t00-00001", 0, feature(None), 6073, 67_757_930_496, Some("00001.mpls"))]);
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.evidence.rivals, vec!["1".to_string()]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown]);
        assert_eq!(
            plan.notes,
            vec![Noted { note: Note::LabelRuleUnavailable, stream: None, detail: LABEL_RULE_UNAVAILABLE.to_string() }]
        );
    }

    #[test]
    fn without_thediscdb_a_dvd_is_planned_by_structure_without_the_label_rule_note() {
        let log = pinned_log(KNOWING, KNOWING_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&log.disc, log.name_only(), &settings, &library));
        assert_eq!(plan.titles, vec![planned("t00-title01", 0, feature(None), 7274, 7_098_400_768, None)]);
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown]);
        // A DVD has no Java menus: the label rule never applies there, so nothing needs recording.
        assert_eq!(plan.notes, Vec::<Noted>::new());
    }

    #[test]
    fn without_thediscdb_expendables_plans_its_two_labelled_cuts_as_editions() {
        let log = pinned_log(EXPENDABLES, EXPENDABLES_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&log.disc, log.name_only(), &settings, &library));
        // 8.3 rule 2: two cuts with recognised suffixes, 0.90, each an edition (8.4: the theatrical cut is named beside
        // another cut).
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00756", 41, feature(Some("Unrated Cut")), 7891, 28_831_358_976, Some("00756.mpls")),
                planned("t01-00820", 54, feature(Some("Theatrical Cut")), 7587, 27_736_528_896, Some("00820.mpls")),
            ]
        );
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Labels));
        assert_eq!((plan.title_confidence, plan.mode), (0.90, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown]);
        assert_eq!(plan.notes, Vec::<Noted>::new());
    }

    #[test]
    fn the_label_variant_is_rechosen_once_the_original_language_is_known() {
        let disc = orphanage();
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = orphanage_search();
        let (settings, library) = (Settings::default(), LibraryFacts::default());

        // English original: the first pass's variant (title 1, without a language suffix) stays.
        let english = orphanage_record("en", Some(100));
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&english)), &settings, &library));
        assert_eq!((plan.identity.step, plan.identity.confidence), (IdentityStep::TmdbOne, 0.90));
        assert_eq!(plan.identity.tmdb, Some(movie_id(6537)));
        assert_eq!(plan.titles, vec![planned("t00-00001", 1, feature(None), 6000, 30_000_000_000, Some("00001.mpls"))]);
        // No second pass: an English original wants English only (`original_two_letter` keeps TMDb's "en").
        assert_eq!(plan.wanted, wanted_languages(Some("en")));
        assert!(plan.wanted.original_is_english && plan.wanted.original.is_empty());
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.starts_with("8.3 rule 2 chose")));

        // Spanish original: the second pass picks the variant whose audio covers English and Spanish (title 2); the cut,
        // its edition and the confidence do not change.
        let spanish = orphanage_record("es", Some(100));
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&spanish)), &settings, &library));
        assert_eq!(plan.identity.original_language.as_deref(), Some("es"));
        assert_eq!(plan.titles, vec![planned("t00-00002", 2, feature(None), 6000, 31_000_000_000, Some("00002.mpls"))]);
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Labels));
        assert_eq!((plan.title_confidence, plan.mode), (0.90, Mode::Direct));
        assert_eq!(plan.wanted, wanted_languages(Some("es")));
        assert_eq!(plan.wanted.original, vec!["spa".to_string()]);
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(plan.notes, Vec::<Noted>::new());
        assert!(plan
            .evidence
            .sentences
            .contains(&"8.3 rule 2 chose each cut's variant again with the original language (spa)".to_string()));
    }

    #[test]
    fn a_second_label_pass_keeps_every_cut_and_changes_only_the_variant() {
        // Two cuts, each in an English variant and an English and Spanish variant: the second pass (once TMDb says the
        // film is Spanish) re-chooses the variant of each cut and nothing else. The two variants of a cut play the same
        // clips (one segment map), so the disc has two groups, not the four equal-length groups that 8.2 reads as TV.
        let disc = made_disc(
            true,
            "THE_ORPHANAGE",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "1", "31000000000", "FPL_MainFeature_SPA", ENG_SPA),
                made(3, "1:40:00", "16", "00003.mpls", "3", "32000000000", "FPL_MainFeature_UR", ENG),
                made(4, "1:40:00", "16", "00004.mpls", "3", "33000000000", "FPL_MainFeature_UR_SPA", ENG_SPA),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = orphanage_search();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let roles = |plan: &Plan| plan.titles.iter().map(|title| (title.title, title.role.clone())).collect::<Vec<_>>();
        let cuts = |first: u32, second: u32| {
            vec![(first, feature(Some("Theatrical Cut"))), (second, cut(Some("Unrated Cut")))]
        };

        let english = orphanage_record("en", Some(100));
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&english)), &settings, &library));
        assert_eq!(roles(&plan), cuts(1, 3));
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.starts_with("8.3 rule 2 chose")));

        let spanish = orphanage_record("es", Some(100));
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&spanish)), &settings, &library));
        assert_eq!(roles(&plan), cuts(2, 4));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Labels));
        assert_eq!((plan.title_confidence, plan.mode), (0.90, Mode::Direct));
        assert!(plan
            .evidence
            .sentences
            .contains(&"8.3 rule 2 chose each cut's variant again with the original language (spa)".to_string()));
    }

    /// Answers that are not today's: sound in these languages, and sound for blind viewers kept.
    fn chosen(sound_languages: SoundLanguages) -> Answers {
        Answers {
            sound_languages,
            sound_for_blind: KeepOrLeave::Keep,
            before_choices: false,
            ..Answers::before_choices(&Settings::default())
        }
    }

    /// A TheDiscDB record that names title 1 of such a disc, and nothing else, as the film.
    fn orphanage_database() -> DiscDbRecord {
        serde_json::from_value(json!({
            "media": {"title": "The Orphanage", "type": "Movie"},
            "titles": [{"index": 0, "source_file": "00001.mpls", "segment_map": "1", "duration": "1:40:00",
                "item": {"title": "The Orphanage", "type": "MainMovie"}}]
        }))
        .unwrap()
    }

    #[test]
    fn under_thediscdb_the_film_s_own_language_chooses_the_variant() {
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let (search, database) = (orphanage_search(), orphanage_database());
        let spanish = orphanage_record("es", Some(100));
        let run_with = |disc: &Disc, answers: &Answers| {
            let name = disc_name(None, disc.volume_label.as_deref());
            let mut lookups = searched(name.as_ref(), &search, Some(&spanish));
            lookups.discdb_by_fingerprint = Some(&database);
            let plan = super::plan_with(&inputs(disc, lookups, &settings, &library), answers);
            let plan = plan.expect("the disc has titles");
            assert_eq!(plan.evidence.title_rule, Some(TitleRule::Database));
            let notes = plan.notes.into_iter().filter(|noted| noted.note == Note::TitleLeftOut);
            (plan.titles[0].title, plan.titles.len(), notes.map(|noted| noted.detail).collect::<Vec<_>>())
        };
        // Today's languages are English and Spanish, and title 2 has both, but today the listed title stays.
        assert_eq!(run_with(&orphanage(), &Answers::before_choices(&settings)), (1, 1, vec![]));
        let own = chosen(SoundLanguages::List(vec![Language::Own]));
        assert_eq!(run_with(&orphanage(), &own), (2, 1, vec![]));
        // One chosen language each: the listed title stays, and a note names the film's own language.
        let tie = made_disc(
            true,
            "THE_ORPHANAGE",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "2", "31000000000", "FPL_MainFeature_SPA", &[SPA_AC3]),
            ],
        );
        let two = chosen(SoundLanguages::List(vec![Language::Code("eng".to_string()), Language::Own]));
        let lacks = "title 2, another variant of title 1, has Spanish sound that title 1 lacks";
        assert_eq!(run_with(&tie, &two), (1, 1, vec![lacks.to_string()]));
    }

    /// The answers are those of the settings, and an open question stops the plan (KP3-R1).
    #[test]
    fn a_plan_follows_the_answers_of_its_settings() {
        let (disc, library) = (orphanage(), LibraryFacts::default());
        let (search, database, spanish) = (orphanage_search(), orphanage_database(), orphanage_record("es", Some(100)));
        let planned = |keep: Option<Keep>| {
            let settings = Settings { keep, ..Settings::default() };
            let name = disc_name(None, disc.volume_label.as_deref());
            let mut lookups = searched(name.as_ref(), &search, Some(&spanish));
            lookups.discdb_by_fingerprint = Some(&database);
            super::plan(&inputs(&disc, lookups, &settings, &library)).map(|plan| plan.titles[0].title)
        };
        let own = Some(SoundLanguages::List(vec![Language::Own]));
        assert_eq!(planned(None), Ok(1));
        assert_eq!(planned(Some(Keep { sound_languages: own, ..todays_answers() })), Ok(2));
        let open = planned(Some(Keep { cuts: None, ..todays_answers() })).unwrap_err();
        assert!(open.starts_with("not every question on what to keep is answered: cuts."), "{open}");
    }

    #[test]
    fn the_second_pass_runs_when_the_film_s_own_language_adds_one() {
        let own = chosen(SoundLanguages::List(vec![Language::Own]));
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let search = orphanage_search();
        let run_with = |disc: &Disc, original: &str, answers: &Answers| {
            let name = disc_name(None, disc.volume_label.as_deref());
            let record = orphanage_record(original, Some(100));
            let lookups = searched(name.as_ref(), &search, Some(&record));
            super::plan_with(&inputs(disc, lookups, &settings, &library), answers).expect("the disc has titles")
        };
        let titles = |plan: &Plan| plan.titles.iter().map(|title| title.title).collect::<Vec<_>>();
        let again =
            |code: &str| format!("8.3 rule 2 chose each cut's variant again with the original language ({code})");

        let plan = run_with(&orphanage(), "es", &own);
        assert_eq!((titles(&plan), plan.title_confidence), (vec![2], 0.90));
        assert!(plan.evidence.sentences.contains(&again("spa")), "{:?}", plan.evidence.sentences);

        // Today's answers hold English from the start, so an English film has no second pass. These learn it only with
        // the film.
        let disc = made_disc(
            true,
            "THE_ORPHANAGE",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", &[SPA_AC3]),
                made(2, "1:40:00", "16", "00002.mpls", "2", "31000000000", "FPL_MainFeature_ENG", ENG),
            ],
        );
        let plan = run_with(&disc, "en", &own);
        assert_eq!(titles(&plan), vec![2]);
        assert!(plan.evidence.sentences.contains(&again("eng")), "{:?}", plan.evidence.sentences);
        let plan = run_with(&disc, "en", &Answers::before_choices(&settings));
        assert_eq!(titles(&plan), vec![2]);
        assert!(!plan.evidence.sentences.contains(&again("eng")), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn the_running_time_is_checked_with_every_version() {
        // TMDb's running time is that of the version that is left out, so the film is the right one all the same.
        let named = made_disc(
            true,
            "THE_ORPHANAGE",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", ENG),
                made(2, "2:10:00", "16", "00002.mpls", "2", "31000000000", "FPL_MainFeature_EXT", ENG),
            ],
        );
        let by_clips = made_disc(
            false,
            "THE_ORPHANAGE",
            &[
                made(1, "2:10:00", "16", "00001.mpls", "1,2,3,4", "31000000000", "", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "1,2,9", "30000000000", "", ENG),
            ],
        );
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let search = orphanage_search();
        let cinema = "title 2 is another version of title 1, and only the cinema version is kept";
        let longest = "title 2 is another version of title 1, and only the longest is kept";
        for (disc, minutes, cuts, confidence, detail) in
            [(&named, 130, Cuts::Cinema, 0.90, cinema), (&by_clips, 100, Cuts::Longest, 0.85, longest)]
        {
            let name = disc_name(None, disc.volume_label.as_deref());
            let record = orphanage_record("en", Some(minutes));
            let run_with = |cuts: Cuts| {
                let answers = Answers { cuts, ..chosen(SoundLanguages::Every) };
                let lookups = searched(name.as_ref(), &search, Some(&record));
                super::plan_with(&inputs(disc, lookups, &settings, &library), &answers).expect("the disc has titles")
            };
            let titles = |plan: &Plan| plan.titles.iter().map(|title| title.title).collect::<Vec<_>>();
            let (every, one) = (run_with(Cuts::Every), run_with(cuts));
            assert_eq!((titles(&every), titles(&one)), (vec![1, 2], vec![1]), "{cuts:?}");
            assert_eq!((one.identity_confidence, every.identity_confidence), (0.90, 0.90), "{cuts:?}");
            assert_eq!((one.title_confidence, one.reviews), (confidence, vec![]), "{cuts:?}");
            let left_out = one.notes.iter().filter(|noted| noted.note == Note::TitleLeftOut);
            let details: Vec<&str> = left_out.map(|noted| noted.detail.as_str()).collect();
            assert_eq!(details, [detail], "{cuts:?}");
        }
    }

    #[test]
    fn a_version_is_settled_before_a_variant_takes_its_place() {
        // With every version title 3 stands for the longer cut, since it has all of title 2's sound and one more track.
        // A version that is left out is not swapped any more, so the note names title 2.
        let described: &[&[(u32, &str)]] = &[ENG_AC3, ENG_AC3_2CH];
        let disc = made_disc(
            true,
            "THE_ORPHANAGE",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", ENG),
                made(2, "2:10:00", "16", "00002.mpls", "2", "31000000000", "FPL_MainFeature_EXT", ENG),
                made(3, "2:10:00", "16", "00003.mpls", "2", "32000000000", "FPL_MainFeature_EXT_Narrative", described),
            ],
        );
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let (search, tmdb) = (orphanage_search(), orphanage_record("en", Some(100)));
        let name = disc_name(None, disc.volume_label.as_deref());
        let run_with = |cuts: Cuts| {
            let answers = Answers { cuts, ..chosen(SoundLanguages::Every) };
            let lookups = searched(name.as_ref(), &search, Some(&tmdb));
            let plan = super::plan_with(&inputs(&disc, lookups, &settings, &library), &answers);
            let plan = plan.expect("the disc has titles");
            let left_out = plan.notes.into_iter().filter(|noted| noted.note == Note::TitleLeftOut);
            let details: Vec<String> = left_out.map(|noted| noted.detail).collect();
            (plan.titles.iter().map(|title| title.title).collect::<Vec<_>>(), details)
        };
        assert_eq!(run_with(Cuts::Every), (vec![1, 3], vec![]));
        let detail = "title 2 is another version of title 1, and only the cinema version is kept";
        assert_eq!(run_with(Cuts::Cinema), (vec![1], vec![detail.to_string()]));
    }

    #[test]
    fn two_main_movies_are_settled_by_what_thediscdb_calls_them() {
        let disc = made_disc(
            false,
            "THE_ORPHANAGE",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG),
                made(2, "1:50:00", "16", "00002.mpls", "2", "31000000000", "", ENG),
            ],
        );
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let (search, tmdb) = (orphanage_search(), orphanage_record("en", Some(100)));
        let name = disc_name(None, disc.volume_label.as_deref());
        let answers = Answers { cuts: Cuts::Longest, ..chosen(SoundLanguages::Every) };
        let planned = |second: &str| {
            let database: DiscDbRecord = serde_json::from_value(json!({
                "media": {"title": "The Orphanage", "type": "Movie"},
                "titles": [
                    {"index": 0, "source_file": "00001.mpls", "segment_map": "1", "duration": "1:40:00",
                        "item": {"title": "The Orphanage", "type": "MainMovie"}},
                    {"index": 1, "source_file": "00002.mpls", "segment_map": "2", "duration": "1:50:00",
                        "item": {"title": second, "type": "MainMovie"}}
                ]
            }))
            .unwrap();
            let mut lookups = searched(name.as_ref(), &search, Some(&tmdb));
            lookups.discdb_by_fingerprint = Some(&database);
            let plan = super::plan_with(&inputs(&disc, lookups, &settings, &library), &answers);
            let plan = plan.expect("the disc has titles");
            assert_eq!(plan.evidence.title_rule, Some(TitleRule::Database));
            (plan.titles.iter().map(|title| title.title).collect::<Vec<_>>(), plan.title_confidence, plan.reviews)
        };
        assert_eq!(planned("The Orphanage (Extended Cut)"), (vec![2], 0.98, vec![]));
        assert_eq!(planned("Another Film"), (vec![1, 2], 0.60, vec![ReviewReason::MultipleFeatures]));
    }

    #[test]
    fn a_plan_of_today_s_rules_has_no_new_note() {
        // One disc for each way a variant is chosen or left out: (the segment map, the comment and the sound of each
        // title, the film's original language, the titles of today's plan). The variants of a cut play the same clips,
        // so that three of them are not taken for episodes.
        type Row<'a> = (&'a str, &'a str, &'a [&'a [(u32, &'a str)]]);
        let described: &[&[(u32, &str)]] = &[ENG_AC3, ENG_AC3_2CH];
        let discs: [(&[Row<'_>], &str, &[u32]); 5] = [
            (
                &[
                    ("1", "FPL_MainFeature", ENG),
                    ("1", "FPL_MainFeature_JPN", &[ENG_AC3, JPN_AC3]),
                    ("1", "FPL_MainFeature_SPA", &[ENG_AC3, SPA_AC3, FRA_AC3]),
                ],
                "en",
                &[1],
            ),
            (&[("1", "FPL_MainFeature", ENG), ("1", "FPL_MainFeature_Narrative", described)], "en", &[1]),
            (&[("1", "FPL_MainFeature", ENG_SPA), ("1", "FPL_MainFeature_Narrative", described)], "en", &[1]),
            (
                &[
                    ("1", "FPL_MainFeature", ENG),
                    ("2", "FPL_MainFeature_UR", ENG),
                    ("2", "FPL_MainFeature_UR_Narrative", described),
                ],
                "en",
                &[1, 2],
            ),
            // A tie: one wanted language each.
            (&[("1", "FPL_MainFeature", ENG), ("1", "FPL_MainFeature_SPA", &[SPA_AC3])], "es", &[1]),
        ];
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let search = orphanage_search();
        let database = orphanage_database();
        for (rows, original, expected) in discs {
            let playlists: Vec<String> = (1..=rows.len()).map(|number| format!("{number:05}.mpls")).collect();
            let titles: Vec<Made<'_>> = (1u32..)
                .zip(rows.iter().zip(&playlists))
                .map(|(number, ((segments, comment, audio), playlist))| {
                    made(number, "1:40:00", "16", playlist, segments, "30000000000", comment, audio)
                })
                .collect();
            let disc = made_disc(true, "THE_ORPHANAGE", &titles);
            let name = disc_name(None, disc.volume_label.as_deref());
            let record = orphanage_record(original, Some(100));
            for listed in [None, Some(&database)] {
                let mut lookups = searched(name.as_ref(), &search, Some(&record));
                lookups.discdb_by_fingerprint = listed;
                let given = inputs(&disc, lookups, &settings, &library);
                let today = run(&given);
                let rule = if listed.is_some() { TitleRule::Database } else { TitleRule::Labels };
                assert_eq!(today.evidence.title_rule, Some(rule), "{rows:?}");
                assert_eq!(today.titles.iter().map(|title| title.title).collect::<Vec<_>>(), expected, "{rows:?}");
                assert!(today.notes.iter().all(|noted| noted.note != Note::TitleLeftOut), "{:?}", today.notes);
                // Other answers do change each of these plans.
                let other = super::plan_with(&given, &chosen(SoundLanguages::Every)).expect("the disc has titles");
                assert_ne!((&other.titles, &other.notes), (&today.titles, &today.notes), "{rows:?}");
            }
        }
    }

    #[test]
    fn with_tmdb_only_autofile_off_a_search_identity_is_capped_at_0_84_and_held() {
        let disc = orphanage();
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = orphanage_search();
        let record = orphanage_record("en", Some(100));
        let library = LibraryFacts::default();

        let on = Settings::default();
        assert!(on.tmdb_only_autofile);
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &on, &library));
        assert_eq!((plan.identity_confidence, plan.identity.review), (0.90, None));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());

        let off = Settings { tmdb_only_autofile: false, ..Settings::default() };
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &off, &library));
        assert_eq!(plan.identity.step, IdentityStep::TmdbOne);
        assert_eq!((plan.identity_confidence, plan.identity.review), (0.84, Some(ReviewReason::IdentityAmbiguous)));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityAmbiguous]);
        // The mode follows the title confidence only (6.2, 6.3); the review reason holds the job later (8.8).
        assert_eq!((plan.title_confidence, plan.mode), (0.90, Mode::Direct));
        assert_eq!(plan.evidence.sentences.last().map(String::as_str), Some("title confidence 0.90: Direct mode (6.2)"));
    }

    #[test]
    fn mode_sentences_name_the_confidence_and_the_mode() {
        let settings = Settings::default();
        assert_eq!(mode_sentence(Kind::Movie, 0.90, 1, &settings), "title confidence 0.90: Direct mode (6.2)");
        assert_eq!(mode_sentence(Kind::Tv, 0.98, 3, &settings), "title confidence 0.98: Direct mode (6.2)");
        assert_eq!(
            mode_sentence(Kind::Tv, 0.6, 3, &settings),
            "title confidence 0.60, a TV disc: Direct mode for every planned title (8.8)"
        );
        assert_eq!(
            mode_sentence(Kind::Movie, 0.6, 1, &settings),
            "title confidence 0.60, 1 candidate title (limit 4): Direct mode for all of them (8.8)"
        );
        assert_eq!(
            mode_sentence(Kind::Movie, 0.6, 4, &settings),
            "title confidence 0.60, 4 candidate titles (limit 4): Direct mode for all of them (8.8)"
        );
        assert_eq!(
            mode_sentence(Kind::Movie, 0.6, 5, &settings),
            "title confidence 0.60, 5 candidate titles (limit 4): whole-disc copy mode (6.3)"
        );
        assert_eq!(
            mode_sentence(Kind::Tv, 0.6, 0, &settings),
            "title confidence 0.60, 0 candidate titles (limit 4): whole-disc copy mode (6.3)"
        );
    }

    #[test]
    fn several_plausible_results_hold_the_identity_at_0_50() {
        let disc = orphanage();
        let name = disc_name(None, disc.volume_label.as_deref());
        let text = search_json(&[
            ("movie", 6537, "The Orphanage", "El orfanato", "2007-05-20"),
            ("movie", 9999, "The Orphanage", "The Orphanage", "1990-01-01"),
        ]);
        let search = parse_search(&text, "search.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, None), &settings, &library));
        assert_eq!(plan.identity.step, IdentityStep::TmdbSeveral);
        assert_eq!((plan.identity_confidence, plan.identity.review), (0.50, Some(ReviewReason::IdentityAmbiguous)));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityAmbiguous]);
    }

    #[test]
    fn a_search_identity_of_the_planned_kind_keeps_the_structural_plan_in_direct_mode() {
        // The same disc and search with a movie result: the kinds agree, so rule 3's 0.85 and Direct mode stand.
        let disc = made_disc(false, "SHOW", &[made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG)]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = parse_search(&search_json(&[("movie", 99, "Show", "Show", "2010-01-01")]), "search.json").unwrap();
        let record = parse_movie(&tmdb_movie_json(99, "Show", "Show", "2010-01-01", "en", Some(100)), "movie.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library));
        assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::TmdbOne, Some(movie_id(99))));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
    }

    #[test]
    fn an_unnamed_cut_holds_the_plan_at_0_60_for_a_direct_rip() {
        let disc = made_disc(
            true,
            "TWO_CUTS",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "2", "31000000000", "FPL_MainFeature_DC", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00001", 1, feature(Some("Theatrical Cut")), 6000, 30_000_000_000, Some("00001.mpls")),
                planned("t01-00002", 2, cut(None), 6000, 31_000_000_000, Some("00002.mpls")),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::UnnamedCut]);
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, 2 candidate titles (limit 4): Direct mode for all of them (8.8)")
        );
    }

    #[test]
    fn feature_min_minutes_decides_which_groups_are_rivals() {
        let disc = two_rivals();
        let library = LibraryFacts::default();

        // The default 45: both titles are kept and are rivals (47 is within 10% of 50) with different content (rule
        // 3.7). Structural rivals carry no edition name.
        let default = Settings::default();
        assert_eq!(default.feature_min_minutes, 45);
        let plan = run(&inputs(&disc, LookupInputs::default(), &default, &library));
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00001", 1, cut(None), 3000, 4_000_000_000, Some("00001.mpls")),
                planned("t01-00002", 2, cut(None), 2820, 3_000_000_000, Some("00002.mpls")),
            ]
        );
        assert_eq!(plan.evidence.rivals, vec!["1".to_string(), "2".to_string()]);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::MultipleFeatures]);

        // 48: only the 50-minute title is kept, one rival (rule 3.5).
        let longer = Settings { feature_min_minutes: 48, ..Settings::default() };
        let plan = run(&inputs(&disc, LookupInputs::default(), &longer, &library));
        assert_eq!(plan.titles, vec![planned("t00-00001", 1, feature(None), 3000, 4_000_000_000, Some("00001.mpls"))]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown]);
    }

    #[test]
    fn minlength_s_decides_the_candidates() {
        let disc = made_disc(
            false,
            "SHORT_AND_LONG",
            &[
                made(1, "0:01:40", "0", "00001.mpls", "1", "100000000", "", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "2", "30000000000", "", ENG),
            ],
        );
        let library = LibraryFacts::default();
        let default = Settings::default();
        assert_eq!(default.minlength_s, 120);
        let plan = run(&inputs(&disc, LookupInputs::default(), &default, &library));
        assert_eq!(plan.evidence.candidates, vec![2]);
        assert_eq!(plan.evidence.groups.len(), 1);

        let shorter = Settings { minlength_s: 60, ..Settings::default() };
        let plan = run(&inputs(&disc, LookupInputs::default(), &shorter, &library));
        assert_eq!(plan.evidence.candidates, vec![1, 2]);
        assert_eq!(plan.evidence.groups.len(), 2);
        // The 100-second title is a candidate but not a feature: the plan is the same.
        assert_eq!(plan.titles, vec![planned("t00-00002", 2, feature(None), 6000, 30_000_000_000, Some("00002.mpls"))]);
    }

    #[test]
    fn auto_threshold_decides_the_mode() {
        let log = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API);
        let library = LibraryFacts::default();
        let default = Settings::default();
        assert_eq!(default.auto_threshold, 0.85);
        let plan = run(&inputs(&log.disc, log.name_only(), &default, &library));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));

        // With no direct rip below the threshold (design part 8.1), so that the threshold alone decides.
        let stricter = Settings { auto_threshold: 0.90, direct_candidates_max: 0, ..Settings::default() };
        let plan = run(&inputs(&log.disc, log.name_only(), &stricter, &library));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Copy));
    }

    #[test]
    fn an_unmapped_tv_disc_is_suggested_by_runtime_at_0_60_with_tv_unmapped() {
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        // The play-all title makes the groups' lengths differ by more than 15%, so the season marker decides (8.2).
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::SeasonMarker));
        assert_eq!(plan.evidence.groups.len(), 4);
        // Title 4 (play all) is never suggested; the season comes from the name, the episodes start at 1 (8.5).
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, Some(2), &[1], None),
                suggested("t01-00002", 2, Some(2), &[2], None),
                suggested("t02-00003", 3, Some(2), &[3], None),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped]);
        assert_eq!(plan.session, None);
        assert_eq!(plan.evidence.title_rule, None);
        // TV by its season marker: 8.3 rule 2 is never reached, so no label-rule note (10.2).
        assert_eq!(plan.notes, Vec::<Noted>::new());
    }

    #[test]
    fn the_plan_suggests_in_the_order_of_the_discs_format() {
        // A Blu-ray with no TheDiscDB record whose playlists are not in title order: title 2 plays from 00001.mpls.
        let disc = made_disc(
            false,
            "SHOW_S2_D1",
            &[
                made(1, "0:22:00", "5", "00003.mpls", "1", "4000000000", "", ENG),
                made(2, "0:22:30", "5", "00001.mpls", "2", "4100000000", "", ENG),
                made(3, "0:23:00", "5", "00002.mpls", "3", "4200000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        let mut planned: Vec<(u32, Vec<u32>)> = plan
            .titles
            .iter()
            .filter_map(|title| match &title.role {
                PlannedRole::Episode(episode) => Some((title.title, episode.episodes.clone())),
                _ => None,
            })
            .collect();
        planned.sort();
        let groups = kind::groups(&disc, &kind::candidate_filter(&disc, &settings));
        let order = tv::suggest_order(tv::disc_format(&disc));
        let found = tv::unmapped(&groups, &disc, order, Some(2), Some(1), None, None, false);
        let mut expected: Vec<(u32, Vec<u32>)> = found
            .episodes
            .into_iter()
            .map(|item| (item.title, item.episode.episodes))
            .collect();
        expected.sort();
        assert_eq!(planned, expected);
        // A Blu-ray's suggestions follow its playlists (T43-R4's table).
        assert_eq!(order, tv::SuggestOrder::Source);
        assert_eq!(planned, vec![(1, vec![3]), (2, vec![1]), (3, vec![2])]);
    }

    #[test]
    fn a_tv_search_identity_names_the_suggested_episodes_from_its_season() {
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_search();
        let record = show_record(2);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library));
        // 8.1 step 4 for TV: season 2's median episode (22 minutes) is within 15% of the median episode-length group
        // (22.5 minutes, the play-all group left out).
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::TmdbOne, 0.90));
        assert_eq!(plan.identity.tmdb, Some(show_id(99)));
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, Some(2), &[1], Some("One")),
                suggested("t01-00002", 2, Some(2), &[2], Some("Two")),
                suggested("t02-00003", 3, Some(2), &[3], Some("Three")),
            ]
        );
        assert_eq!(plan.reviews, vec![ReviewReason::TvUnmapped]);
        // An unmapped disc does not join a session until review confirms its episodes.
        assert_eq!(plan.session, None);
    }

    /// TMDb's `/search/multi` answer for "SHOW" with the show and one film of its name (synthetic, TMDb's shape).
    fn show_and_film_search() -> TmdbSearch {
        let results = [("tv", 99, "Show", "Show", "2010-01-01"), ("movie", 97, "Show", "Show", "2012-06-01")];
        parse_search(&search_json(&results), "search.json").unwrap()
    }

    #[test]
    fn a_tv_plan_with_the_films_record_in_hand_asks_for_the_shows() {
        // T42-R14: the chain fetched the film's record before the kind was known (ruling A2); the plan says TV, so the
        // show is the record to fetch, the film's is dropped and the TMDb lookup is pending.
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_and_film_search();
        let film_json = tmdb_movie_json(97, "Show", "Show", "2012-06-01", "en", Some(100));
        let film = parse_movie(&film_json, "movie.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&film)), &settings, &library));
        assert_eq!(plan.kind, Kind::Tv);
        assert!(plan.identity.lookup_pending);
        assert_eq!(plan.identity.tmdb, Some(show_id(99)));
        let pending_sentence = "the TMDb lookup is pending".to_string();
        assert!(plan.identity.evidence.contains(&pending_sentence), "{:?}", plan.identity.evidence);
        let sentence =
            format!("{RECORD_CHOSEN_AGAIN}tmdb tv/99 in place of tmdb movie/97, which the next lookup round asks for");
        assert!(plan.evidence.sentences.contains(&sentence), "{:?}", plan.evidence.sentences);
        // `lazymkv-dev plan`'s second run under G3 sets the pending flag itself; it gives the same plan, but for the
        // mark that the kind's TMDb match could not be read, and its sentence (T44-R12).
        let pending = LookupInputs { tmdb_pending: true, ..searched(name.as_ref(), &search, Some(&film)) };
        let mut again = run(&inputs(&disc, pending, &settings, &library));
        assert!(again.evidence.kind_lookup_pending);
        again.evidence.kind_lookup_pending = false;
        again.evidence.sentences.retain(|sentence| sentence != KIND_LOOKUP_PENDING);
        assert_eq!(again, plan);
    }

    #[test]
    fn the_shows_record_in_hand_leaves_nothing_pending() {
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_and_film_search();
        let record = show_record(2);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library));
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::TmdbOne, 0.90));
        assert_eq!(plan.identity.tmdb, Some(show_id(99)));
        assert!(!plan.identity.lookup_pending);
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.starts_with(RECORD_CHOSEN_AGAIN)));
    }

    #[test]
    fn a_record_tmdb_does_not_have_leaves_nothing_pending() {
        // TMDb answered 404 for the show's record: no record is in hand, so nothing is asked again.
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_and_film_search();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, None), &settings, &library));
        assert_eq!(plan.identity.tmdb, Some(show_id(99)));
        assert!(!plan.identity.lookup_pending);
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.starts_with(RECORD_CHOSEN_AGAIN)));
    }

    /// A made-up film record of movie 999, another identity than the one the owner or a remembered decision names.
    fn another_film_record() -> TmdbRecord {
        parse_movie(&tmdb_movie_json(999, "Other", "Other", "2001-01-01", "en", Some(100)), "movie.json").unwrap()
    }

    #[test]
    fn a_reviewed_identity_with_another_record_in_hand_is_not_chosen_again() {
        // The kind plays no part in a reviewed identity: the other record is dropped and nothing is marked pending.
        let disc = one_feature("30000000000");
        let record = another_film_record();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };
        let lookups = LookupInputs { record: Some(&record), ..LookupInputs::default() };
        let mut planned_inputs = inputs(&disc, lookups, &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        let plan = run(&planned_inputs);
        assert_eq!(plan.identity.tmdb, Some(movie_id(6537)));
        assert!(!plan.identity.lookup_pending);
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.starts_with(RECORD_CHOSEN_AGAIN)));
    }

    #[test]
    fn a_remembered_identity_with_another_record_in_hand_is_not_chosen_again() {
        let disc = one_feature("30000000000");
        let record = another_film_record();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = remembered_film(vec![remembered_title("00001.mpls", "1", 6000, TitleRole::Feature)]);
        let lookups = LookupInputs { record: Some(&record), ..LookupInputs::default() };
        let mut planned_inputs = inputs(&disc, lookups, &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        let plan = run(&planned_inputs);
        assert_eq!(plan.identity.tmdb, Some(movie_id(6537)));
        assert!(!plan.identity.lookup_pending);
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.starts_with(RECORD_CHOSEN_AGAIN)));
    }

    #[test]
    fn an_unmapped_disc_continues_its_season_session_from_the_next_unassigned_episode() {
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_search();
        let record = show_record(2);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let sessions = [session_with(99, 2, None, "EARLIER", &[(1, 7), (2, 8), (3, 9)])];
        let mut planned_inputs = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
        planned_inputs.sessions = &sessions;
        let plan = run(&planned_inputs);
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, Some(2), &[4], Some("Four")),
                suggested("t01-00002", 2, Some(2), &[5], Some("Five")),
                suggested("t02-00003", 3, Some(2), &[6], Some("Six")),
            ]
        );
        assert_eq!(plan.session, None);
    }

    /// The episode numbers each planned title holds, in plan order.
    fn episode_numbers(plan: &Plan) -> Vec<Vec<u32>> {
        let mut numbers = Vec::new();
        for title in &plan.titles {
            match &title.role {
                PlannedRole::Episode(episode) => numbers.push(episode.episodes.clone()),
                other => panic!("{other:?}"),
            }
        }
        numbers
    }

    /// The plan of an unknown TV scan of season 2 under `fingerprint`, with a stored session of the show holding
    /// episodes 1 to 3 under "FP".
    fn replanned_with_stored_entries(fingerprint: &str) -> Plan {
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_search();
        let record = show_record(2);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let sessions = [session_with(99, 2, None, "FP", &[(1, 7), (2, 8), (3, 9)])];
        let mut planned_inputs = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
        planned_inputs.fingerprint = Some(fingerprint);
        planned_inputs.sessions = &sessions;
        run(&planned_inputs)
    }

    #[test]
    fn a_discs_own_entries_do_not_count_as_taken_when_it_is_planned_again() {
        let plan = replanned_with_stored_entries("FP");
        let starts = episode_numbers(&plan);
        assert_eq!(starts, vec![vec![1], vec![2], vec![3]]);
        assert!(plan.evidence.sentences.contains(&own_entries_do_not_count("99-s02.json")));
    }

    #[test]
    fn another_discs_entries_still_count_as_taken() {
        let plan = replanned_with_stored_entries("OTHER");
        let starts = episode_numbers(&plan);
        assert_eq!(starts, vec![vec![4], vec![5], vec![6]]);
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.contains("do not count as taken")));
    }

    #[test]
    fn without_a_parsed_season_the_shows_single_open_session_gives_the_season() {
        let disc = episodes_disc("SHOW_D2", false);
        let name = disc_name(None, disc.volume_label.as_deref());
        assert_eq!(name.as_ref().map(|name| name.season), Some(None));
        let search = show_search();
        let record = show_record(3);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        // Season 1 is closed (both of its episodes assigned); season 3 is the show's one open session.
        let sessions = [
            session_with(99, 1, Some(2), "OLDER", &[(1, 0), (2, 1)]),
            session_with(99, 3, None, "EARLIER", &[(1, 7), (2, 8)]),
        ];
        assert!(sessions[0].closed);
        let mut planned_inputs = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
        planned_inputs.sessions = &sessions;
        let plan = run(&planned_inputs);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::TmdbMatch));
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, Some(3), &[3], Some("Three")),
                suggested("t01-00002", 2, Some(3), &[4], Some("Four")),
                suggested("t02-00003", 3, Some(3), &[5], Some("Five")),
            ]
        );
    }

    #[test]
    fn without_a_season_or_a_session_the_suggestions_have_no_season_and_keep_title_order() {
        let disc = episodes_disc("SHOW_D1", false);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, None, &[1], None),
                suggested("t01-00002", 2, None, &[2], None),
                suggested("t02-00003", 3, None, &[3], None),
            ]
        );
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped]);
        assert_eq!(plan.session, None);
    }

    #[test]
    fn with_several_open_sessions_and_no_parsed_season_review_asks_for_the_season() {
        let disc = episodes_disc("SHOW_D1", false);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_search();
        let record = show_record(3);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        // Seasons 2 and 3 are both open, so neither is the show's single open session (8.5).
        let sessions = [session_with(99, 2, None, "A", &[(1, 7)]), session_with(99, 3, None, "B", &[(1, 8)])];
        let mut planned_inputs = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
        planned_inputs.sessions = &sessions;
        let plan = run(&planned_inputs);
        assert_eq!(plan.identity.tmdb, Some(show_id(99)));
        // 8.5 "failing that, suggestions start at the first episode and review asks for the season".
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, None, &[1], None),
                suggested("t01-00002", 2, None, &[2], None),
                suggested("t02-00003", 3, None, &[3], None),
            ]
        );
        assert_eq!(plan.reviews, vec![ReviewReason::TvUnmapped]);
        assert_eq!(plan.session, None);
        assert!(plan
            .evidence
            .sentences
            .contains(&"the show has several open season sessions: review asks for the season (8.5)".to_string()));
        // PU-15: disc 2 goes on neither session, so it is suggested no number, and no word is said of earlier discs.
        let name = disc_name(None, Some("SHOW_D2"));
        planned_inputs.lookups.name = name.as_ref();
        let plan = run(&planned_inputs);
        assert_eq!(episode_numbers(&plan), vec![Vec::<u32>::new(); 3]);
        let asked = "the disc's name says disc 2 and its season is not known: review asks for its first episode (8.5)";
        let sentences = &plan.evidence.sentences;
        assert!(sentences.contains(&asked.to_string()), "{sentences:?}");
        assert!(!sentences.contains(&FIRST_EPISODE_ASKED.to_string()), "{sentences:?}");
    }

    /// The plan of a disc named `label` that no database knows: three titles of 44 minutes of the show 99, whose season
    /// 1 TMDb lists with episodes of 44 minutes, with `sessions` stored.
    fn three_of_season_1(label: &str, sessions: &[SeasonSession]) -> Plan {
        let titles = [
            made(1, "0:44:00", "5", "00001.mpls", "1", "8000000000", "", ENG),
            made(2, "0:44:10", "5", "00002.mpls", "2", "8000000000", "", ENG),
            made(3, "0:44:20", "5", "00003.mpls", "3", "8000000000", "", ENG),
        ];
        let disc = made_disc(false, label, &titles);
        let name = disc_name(None, disc.volume_label.as_deref());
        let results = [("tv", 99, "Made Up", "Made Up", "2010-01-01")];
        let search = parse_search(&search_json(&results), "search.json").unwrap();
        let names = ["One", "Two", "Three", "Four", "Five", "Six"];
        let episodes: Vec<(u32, &str, Option<u32>)> =
            (1..).zip(names).map(|(number, name)| (number, name, Some(44))).collect();
        let show = tmdb_tv_json(99, "Made Up", "2010-01-01", "en", &[(1, episodes.as_slice())]);
        let record = parse_tv(&show, "tv.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let mut planned_inputs = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
        planned_inputs.sessions = sessions;
        run(&planned_inputs)
    }

    /// PU-15's evidence sentence for disc 2.
    const FIRST_EPISODE_ASKED: &str = "the disc's name says disc 2 and no earlier disc of the season is known: review \
         asks for its first episode (8.5)";

    #[test]
    fn a_disc_that_says_disc_2_with_no_earlier_disc_is_planned_with_no_numbers() {
        let plan = three_of_season_1("MADE_UP_S1_D2", &[]);
        assert_eq!((plan.kind, plan.reviews.as_slice()), (Kind::Tv, &[ReviewReason::TvUnmapped][..]));
        assert_eq!(episode_numbers(&plan), vec![Vec::<u32>::new(); 3]);
        assert!(plan.titles.iter().all(|title| title.suggested && title.role == episode(Some(1), &[], None)));
        let sentences = &plan.evidence.sentences;
        assert!(sentences.iter().any(|sentence| sentence == FIRST_EPISODE_ASKED), "{sentences:?}");
        assert!(!sentences.iter().any(|sentence| sentence.contains("suggested")), "{sentences:?}");
        // The same disc as disc 1 is suggested episodes 1 to 3.
        let plan = three_of_season_1("MADE_UP_S1_D1", &[]);
        assert_eq!((plan.kind, plan.reviews.as_slice()), (Kind::Tv, &[ReviewReason::TvUnmapped][..]));
        assert_eq!(episode_numbers(&plan), vec![vec![1], vec![2], vec![3]]);
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.contains("first episode")));
    }

    #[test]
    fn a_session_starts_disc_2_only_when_it_holds_episode_1() {
        // The disc before is known by its show and season alone: no answer gave its episodes yet.
        let attached = session_with(99, 1, None, "EARLIER", &[]);
        let plan = three_of_season_1("MADE_UP_S1_D2", &[attached]);
        assert_eq!(episode_numbers(&plan), vec![Vec::<u32>::new(); 3]);
        let sentences = &plan.evidence.sentences;
        assert!(sentences.contains(&FIRST_EPISODE_ASKED.to_string()), "{sentences:?}");
        assert!(sentences.contains(&"season session 99-s01.json gives season 1".to_string()), "{sentences:?}");
        let holding = session_with(99, 1, None, "EARLIER", &[(1, 7), (2, 8), (3, 9)]);
        let plan = three_of_season_1("MADE_UP_S1_D2", &[holding]);
        assert_eq!(episode_numbers(&plan), vec![vec![4], vec![5], vec![6]]);
        let sentences = &plan.evidence.sentences;
        assert!(!sentences.contains(&FIRST_EPISODE_ASKED.to_string()), "{sentences:?}");
        let starts = "season session 99-s01.json gives season 1 and starts the suggestions at episode 4".to_string();
        assert!(sentences.contains(&starts), "{sentences:?}");
    }

    /// A disc put in after a later one: the episodes that one holds say nothing of where this one starts (PU-15).
    #[test]
    fn a_later_disc_is_planned_with_no_numbers_when_no_disc_holds_episode_1() {
        let sessions = [session_with(99, 1, None, "ANOTHER", &[(4, 7), (5, 8), (6, 9)])];
        let plan = three_of_season_1("MADE_UP_S1_D3", &sessions);
        assert_eq!(episode_numbers(&plan), vec![Vec::<u32>::new(); 3]);
        let sentences = &plan.evidence.sentences;
        let asked = "the disc's name says disc 3 and no known disc of the season holds episode 1: review asks for its \
                     first episode (8.5)";
        assert!(sentences.contains(&asked.to_string()), "{sentences:?}");
        assert!(sentences.contains(&"season session 99-s01.json gives season 1".to_string()), "{sentences:?}");
        assert!(!sentences.iter().any(|sentence| sentence.contains("starts the suggestions")), "{sentences:?}");
        // The same disc as disc 1 is suggested episodes 1 to 3.
        let plan = three_of_season_1("MADE_UP_S1_D1", &sessions);
        assert_eq!(episode_numbers(&plan), vec![vec![1], vec![2], vec![3]]);
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.contains("first episode")));
    }

    #[test]
    fn a_play_all_title_makes_a_movie_disc_tv_and_is_never_suggested() {
        // Three titles of 22 to 23 minutes and their play-all (title 4): the lengths differ by more than 15% and the
        // name has no season marker, so 8.2 says movie; 8.3 rule 3.1 then finds the play-all title: the disc is TV (8.5).
        let disc = episodes_disc("BOXSET", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::PlayAll));
        // The play-all group stays in the evidence but is never suggested and never counts as an episode.
        assert_eq!(plan.evidence.groups.len(), 4);
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, None, &[1], None),
                suggested("t01-00002", 2, None, &[2], None),
                suggested("t02-00003", 3, None, &[3], None),
            ]
        );
        assert_eq!(plan.evidence.title_rule, None);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped]);
        // Rule 2 was reached (rule 1 had no record) and MakeMKV did not report Java: the label rule's note (10.2).
        assert_eq!(
            plan.notes,
            vec![Noted { note: Note::LabelRuleUnavailable, stream: None, detail: LABEL_RULE_UNAVAILABLE.to_string() }]
        );
        assert!(plan
            .evidence
            .sentences
            .contains(&"8.3 rule 3.1: group 1,2,3 is a play-all title, so the disc is TV (8.5)".to_string()));
    }

    #[test]
    fn every_play_all_title_is_dropped_from_the_suggestions() {
        // Five episodes (segments 1 to 5) and two play-all titles: title 6 plays 1,2,3 and title 7 plays 4,5. The season
        // marker makes the disc TV (8.2); 8.5 "play all titles are dropped".
        let disc = made_disc(
            false,
            "SHOW_S1_D1",
            &[
                made(1, "0:22:00", "5", "00001.mpls", "1", "4000000000", "", ENG),
                made(2, "0:22:30", "5", "00002.mpls", "2", "4100000000", "", ENG),
                made(3, "0:23:00", "5", "00003.mpls", "3", "4200000000", "", ENG),
                made(4, "0:22:00", "5", "00004.mpls", "4", "4000000000", "", ENG),
                made(5, "0:22:30", "5", "00005.mpls", "5", "4100000000", "", ENG),
                made(6, "1:07:30", "15", "00006.mpls", "1,2,3", "12300000000", "", ENG),
                made(7, "0:44:30", "10", "00007.mpls", "4,5", "8100000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::SeasonMarker));
        assert_eq!(plan.evidence.groups.len(), 7);
        assert_eq!(
            plan.titles.iter().map(|planned| (planned.title, planned.role.clone(), planned.suggested)).collect::<Vec<_>>(),
            (1..=5).map(|number| (number, episode(Some(1), &[number], None), true)).collect::<Vec<_>>()
        );
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped]);
    }

    #[test]
    fn a_play_all_title_on_a_disc_thediscdb_calls_a_movie_leaves_it_a_movie() {
        // A play-all of three episode-length titles (title 4, segments 1,2,3: rule 3.1's play-all under OR1) beside a
        // 100-minute feature (title 5), without Java. TheDiscDB knows the disc as a movie but lists no title, so rule 1
        // gives no plan and rule 3 decides (8.3). This is the test that keeps plan::plan's TheDiscDB-movie branch
        // covered under OR1.
        let disc = made_disc(
            false,
            "FILM_DISC",
            &[
                made(1, "0:22:00", "5", "00001.mpls", "1", "4000000000", "", ENG),
                made(2, "0:22:30", "5", "00002.mpls", "2", "4100000000", "", ENG),
                made(3, "0:23:00", "5", "00003.mpls", "3", "4200000000", "", ENG),
                made(4, "1:07:30", "15", "00004.mpls", "1,2,3", "12300000000", "", ENG),
                made(5, "1:40:00", "16", "00005.mpls", "5", "30000000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        // A TheDiscDB answer of the API's shape: `media.type` "Movie" with a TMDb ID, and no title.
        let record: DiscDbRecord = serde_json::from_value(json!({
            "media": {"title": "Film", "year": 2010, "type": "Movie", "external_ids": {"tmdb": "77"}},
            "titles": []
        }))
        .unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), discdb_by_fingerprint: Some(&record), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_discdb_one(&plan, movie_id(77), "Film", 2010);
        // 8.2: TheDiscDB states the kind, so 8.3 rule 3.1's play-all does not make the disc TV.
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.titles, vec![planned("t00-00005", 5, feature(None), 6000, 30_000_000_000, Some("00005.mpls"))]);
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.evidence.rivals, vec!["5".to_string()]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert!(!plan.reviews.contains(&ReviewReason::TvUnmapped));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert!(plan.evidence.sentences.contains(
            &"8.3 rule 3.1: group 1,2,3 is play-all shaped, but TheDiscDB states the disc is a movie (8.2), so rule 3 runs \
              without 3.1"
                .to_string()
        ));
        // Rule 1 gave no plan and MakeMKV did not report Java: the label rule's note (10.2).
        assert_eq!(
            plan.notes,
            vec![Noted { note: Note::LabelRuleUnavailable, stream: None, detail: LABEL_RULE_UNAVAILABLE.to_string() }]
        );
    }

    #[test]
    fn an_extras_play_all_on_a_disc_without_thediscdb_leaves_it_a_movie() {
        // OR1: a 100-minute feature and two 5-minute extras with their 10-minute play-all (title 4, segments 2,3). The
        // parts are not episode-length, so the group is not 8.3 rule 3.1's play-all title and the disc stays a movie.
        let disc = made_disc(
            false,
            "EXAMPLE_FILM",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG),
                made(2, "0:05:00", "2", "00002.mpls", "2", "1500000000", "", ENG),
                made(3, "0:05:00", "2", "00003.mpls", "3", "1500000000", "", ENG),
                made(4, "0:10:00", "4", "00004.mpls", "2,3", "3000000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![1]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert!(
            !plan.evidence.sentences.iter().any(|sentence| sentence.starts_with("8.3 rule 3.1")),
            "{:?}",
            plan.evidence.sentences
        );
    }

    #[test]
    fn two_unequal_episodes_beside_an_extras_play_all_plan_the_longer_one_alone_h6() {
        // H6 (accepted as OR1's consequence): two episodes of 50 and 60 minutes (titles 1 and 2) and two 5-minute extras
        // with their 10-minute play-all (title 5, segments 3,4), without TheDiscDB, labels or a season marker. The
        // episodes differ by more than 15%, so 8.2 says movie; the play-all's parts are not episode-length, so it is not
        // rule 3.1's; the 50-minute group is more than 10% short of the 60-minute one, so rule 3 keeps title 2 alone at
        // 0.85 in Direct mode. The identity guards hold the job.
        let disc = made_disc(
            false,
            "EXAMPLE_EPISODES",
            &[
                made(1, "0:50:00", "8", "00001.mpls", "1", "15000000000", "", ENG),
                made(2, "1:00:00", "10", "00002.mpls", "2", "18000000000", "", ENG),
                made(3, "0:05:00", "2", "00003.mpls", "3", "1500000000", "", ENG),
                made(4, "0:05:00", "2", "00004.mpls", "4", "1500000000", "", ENG),
                made(5, "0:10:00", "4", "00005.mpls", "3,4", "3000000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![2]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert!(!plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        // Without an identity the job is held for review all the same.
        assert!(plan.reviews.contains(&ReviewReason::IdentityUnknown), "{:?}", plan.reviews);
    }

    #[test]
    fn a_play_all_shaped_feature_on_a_disc_thediscdb_calls_a_movie_is_an_ordinary_rival() {
        // The feature (title 3, 00800.mpls) plays a 100-minute body clip and a 10-minute credits clip, which MakeMKV also
        // lists as titles 1 and 2 (00001.m2ts, 00002.m2ts). The 10-minute clip is not episode-length, so under OR1 the
        // group is not rule 3.1's play-all title. TheDiscDB knows the disc as a movie but lists no title, so rule 1 gives
        // no plan and rule 3 runs directly (as TheDiscDB's movie kind would make it anyway): the 110-minute "1,2" and the
        // 100-minute "1" are rivals (within 10%), whose segments differ by half, so the plan is 0.60 multiple_features
        // and both are ripped directly. Dropping the play-all-shaped group would have planned the body clip alone at
        // 0.85 and filed the movie without its last clip.
        let disc = made_disc(
            false,
            "FILM_DISC",
            &[
                made(1, "1:40:00", "15", "00001.m2ts", "1", "28000000000", "", ENG),
                made(2, "0:10:00", "1", "00002.m2ts", "2", "2800000000", "", ENG),
                made(3, "1:50:00", "16", "00800.mpls", "1,2", "30800000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let record: DiscDbRecord = serde_json::from_value(json!({
            "media": {"title": "Film", "year": 2010, "type": "Movie", "external_ids": {"tmdb": "77"}},
            "titles": []
        }))
        .unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), discdb_by_fingerprint: Some(&record), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.evidence.rivals, vec!["1".to_string(), "1,2".to_string()]);
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::MultipleFeatures]);
    }

    /// The sentence G1 adds when the only feature rule 3 found is a play-all of other titles (its wording J13's).
    fn held_play_all_sentence(title: u32) -> String {
        format!(
            "8.3 rule 3.5: the only feature, title {title}, is a play-all of other titles (8.5), so the plan is held at \
             0.60 for review"
        )
    }

    #[test]
    fn a_play_all_of_short_parts_that_would_be_the_only_feature_holds_the_plan() {
        // G1: four 11-minute titles (segments 1 to 4) and their 44-minute play-all (title 5), with no TheDiscDB answer,
        // no Java and no season marker. The parts are not episode-length, so under OR1 the play-all is not rule 3.1's
        // and the disc stays a movie; no group lasts feature_min_minutes, so rule 3 keeps the longest, the play-all, as
        // its one rival. It is 8.5's play-all shape, so the plan is held at 0.60; it is ripped directly (T34-R3).
        let disc = made_disc(
            false,
            "EXAMPLE_SHORTS",
            &[
                made(1, "0:11:00", "3", "00001.mpls", "1", "3000000000", "", ENG),
                made(2, "0:11:00", "3", "00002.mpls", "2", "3000000000", "", ENG),
                made(3, "0:11:00", "3", "00003.mpls", "3", "3000000000", "", ENG),
                made(4, "0:11:00", "3", "00004.mpls", "4", "3000000000", "", ENG),
                made(5, "0:44:00", "12", "00005.mpls", "1,2,3,4", "12000000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![5]);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert!(plan.evidence.sentences.contains(&held_play_all_sentence(5)), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn an_extras_play_all_longer_than_the_feature_holds_the_plan_instead_of_ripping_the_extras() {
        // G1: a 95-minute feature (title 1), twelve 10-minute extras (titles 2 to 13, segments 2 to 13) and their
        // 120-minute play-all (title 14). Before OR1 the play-all made this disc TV; under OR1 rule 3 keeps both long
        // groups, and the feature is not within 10% of the play-all, so the play-all is the one rival. Ripping it alone
        // would file the extras as the film: the plan is held at 0.60 instead, and the play-all is ripped directly
        // (T34-R3), so review never files it unseen.
        let playlists: Vec<String> = (1..=14).map(|number| format!("{number:05}.mpls")).collect();
        let parts: Vec<String> = (2..=13).map(|segment| segment.to_string()).collect();
        let play_all = parts.join(",");
        let mut titles = vec![made(1, "1:35:00", "16", &playlists[0], "1", "28000000000", "", ENG)];
        for (index, segment) in parts.iter().enumerate() {
            titles.push(made(index as u32 + 2, "0:10:00", "2", &playlists[index + 1], segment, "1500000000", "", ENG));
        }
        titles.push(made(14, "2:00:00", "24", &playlists[13], &play_all, "18000000000", "", ENG));
        let disc = made_disc(false, "EXAMPLE_FILM", &titles);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![14]);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert!(plan.evidence.sentences.contains(&held_play_all_sentence(14)), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn a_thediscdb_movies_sole_play_all_shaped_feature_is_not_held() {
        // F4 beside G1: the feature (title 3, segments 1,2) plays an 80-minute body clip and a 10-minute credits clip
        // that MakeMKV also lists (titles 1 and 2). The body clip is not within 10% of the feature, so title 3 is rule
        // 3's one rival, and it is 8.5's play-all shape. TheDiscDB knows the disc as a movie (its record lists no
        // title), so the feature is an ordinary rival at 0.85; without TheDiscDB, G1 holds the same plan at 0.60.
        let disc = made_disc(
            false,
            "FILM_DISC",
            &[
                made(1, "1:20:00", "16", "00001.m2ts", "1", "24000000000", "", ENG),
                made(2, "0:10:00", "1", "00002.m2ts", "2", "3000000000", "", ENG),
                made(3, "1:30:00", "17", "00800.mpls", "1,2", "27000000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let record: DiscDbRecord = serde_json::from_value(json!({
            "media": {"title": "Film", "year": 2010, "type": "Movie", "external_ids": {"tmdb": "77"}},
            "titles": []
        }))
        .unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let known = LookupInputs { name: name.as_ref(), discdb_by_fingerprint: Some(&record), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, known, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Discdb));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![3]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert!(!plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert!(!plan.evidence.sentences.contains(&held_play_all_sentence(3)), "{:?}", plan.evidence.sentences);
        // The same disc without TheDiscDB: G1 holds it.
        let unknown = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, unknown, &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![3]);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert!(plan.evidence.sentences.contains(&held_play_all_sentence(3)), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn smiles_feature_is_not_a_play_all_so_it_stays_at_0_85_without_thediscdb() {
        // G1's hold reads 8.5's dropped titles only: SMILE's extras play-all is dropped, but its feature is not a
        // play-all, so rule 3 keeps it at 0.85 in Direct mode. SMILE's scan reports Java, which would let its label
        // decide (rule 2, 0.90), so the scan is read here as if MakeMKV had not reported Java, and rule 3 runs.
        let log = pinned_log(SMILE, SMILE_API);
        let disc = Disc { java_in_use: false, ..log.disc.clone() };
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, log.name_only(), &settings, &library));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert!(!plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
    }

    #[test]
    fn several_search_results_all_of_the_other_kind_hold_the_disc_planned_as_a_movie() {
        // The disc of a_search_identity_of_the_other_kind_than_the_planned_disc_is_held (one 100-minute title named
        // SHOW, planned as a movie at 0.85), with two plausible shows of that name: identify picks none (none is of the
        // planned kind), and every plausible result is TV, so the kind contradiction holds the titles at 0.60.
        let disc = made_disc(false, "SHOW", &[made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG)]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let two_shows = search_json(&[("tv", 99, "Show", "Show", "2010-01-01"), ("tv", 98, "Show", "Show", "2005-03-24")]);
        let search = parse_search(&two_shows, "search.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, None), &settings, &library));
        assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::TmdbSeveral, None));
        assert_eq!(plan.identity.plausible, vec![show_id(99), show_id(98)]);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous]);
        assert!(plan
            .evidence
            .sentences
            .contains(&"every plausible TMDb result is TV but the disc is planned as a movie".to_string()));
        // A mixed-kind list does not hold the titles: identify picks the movie, the kinds agree, and rule 4 remains the
        // guard.
        let mixed = search_json(&[("tv", 99, "Show", "Show", "2010-01-01"), ("movie", 97, "Show", "Show", "2012-06-01")]);
        let search = parse_search(&mixed, "search.json").unwrap();
        let plan = run(&inputs(&disc, searched(name.as_ref(), &search, None), &settings, &library));
        assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::TmdbSeveral, Some(movie_id(97))));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityAmbiguous]);
    }

    #[test]
    fn a_lone_label_cut_with_an_other_suffix_is_planned_unnamed_and_decided_without_an_edition() {
        // F11: a Java disc whose only main-feature label is FPL_MainFeature_IMAX (8.3 rule 2's Other suffix) plans one
        // feature without an edition that the planner does not flag theatrical, at 0.60 with unnamed_cut. The film's
        // library folder already holds an edition-named file, which names a theatrical cut "Theatrical Cut" (8.4): the
        // unnamed cut is decided without an edition, and Remember refuses it until the owner names it.
        let disc = made_disc(
            true,
            "FILM",
            &[made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature_IMAX", ENG)],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let library = LibraryFacts { folder_has_edition_named_file: true, ..LibraryFacts::default() };
        let settings = Settings { movies_root: Some("/srv/media/Movies".to_string()), ..Settings::default() };
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!(plan.titles.iter().map(|planned| planned.role.clone()).collect::<Vec<_>>(), vec![cut(None)]);
        assert!(plan.reviews.contains(&ReviewReason::UnnamedCut), "{:?}", plan.reviews);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        let decision = crate::decision::decide(&crate::decision::DecisionInputs {
            plan: &plan,
            disc: &disc,
            planned: &plan.titles[0],
            title: disc.title(1).unwrap(),
            audio: crate::tracks::audio::AudioFacts::default(),
            subtitles: crate::tracks::subtitle::SubtitleFacts::default(),
            record: None,
            library: &library,
            rip_reviews: Vec::new(),
            read_errors: Vec::new(),
            overrides: None,
            remembered_differs: false,
            missing: Vec::new(),
            folder: None,
            settings: &settings,
        })
        .unwrap();
        assert_eq!(decision.edition, None);
        let overrides = Overrides { identity: Some(movie_id(77)), ..Overrides::default() };
        let made = crate::decision::Made::default();
        assert_eq!(
            crate::decision::remember("0123456789abcdef0123456789abcdef", &disc, &plan, &[decision], &overrides, &made),
            Err("planned title 1 (t00-00001) is a cut without an edition name to remember: name it first (spec 8.4)"
                .to_string())
        );
    }

    #[test]
    fn a_plan_made_with_both_lookups_pending_takes_the_late_answers_and_keeps_its_ripped_titles() {
        // F6 (8.1): TheDiscDB and TMDb were unreachable at the disc phase, so the structure-only plan has no identity
        // (step Nothing, 0, identity_unknown, the lookups pending) and its title was ripped. After AwaitingLookup both
        // answer: TheDiscDB knows the fingerprint as movie 77, and TMDb's record says the film is Spanish.
        let disc = made_disc(false, "FILM_DISC", &[made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG_SPA)]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let pending =
            LookupInputs { name: name.as_ref(), discdb_pending: true, tmdb_pending: true, ..LookupInputs::default() };
        let plan = run(&inputs(&disc, pending, &settings, &library));
        assert_eq!((plan.identity.step, plan.identity_confidence, plan.identity.tmdb), (IdentityStep::Nothing, 0.0, None));
        assert!(plan.identity.lookup_pending);
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown]);
        assert_eq!(plan.wanted, wanted_languages(None));
        let record: DiscDbRecord = serde_json::from_value(json!({
            "media": {"title": "Film", "year": 2010, "type": "Movie", "external_ids": {"tmdb": "77"}},
            "titles": []
        }))
        .unwrap();
        let tmdb = parse_movie(&tmdb_movie_json(77, "Film", "Film", "2010-01-01", "es", Some(100)), "movie.json").unwrap();
        let answered = LookupInputs {
            name: name.as_ref(),
            discdb_by_fingerprint: Some(&record),
            record: Some(&tmdb),
            ..LookupInputs::default()
        };
        let refreshed = refresh_identity(&plan, &answered, &settings, None);
        assert_eq!((refreshed.identity.step, refreshed.identity.tmdb), (IdentityStep::DiscdbOne, Some(movie_id(77))));
        assert_eq!((refreshed.identity_confidence, refreshed.identity.lookup_pending), (0.95, false));
        assert_eq!(refreshed.reviews, Vec::<ReviewReason>::new());
        assert_eq!(refreshed.wanted, wanted_languages(Some("es")));
        // The ripped titles stay as they were: the disc is gone.
        assert_eq!(refreshed.titles, plan.titles);
        assert_eq!(
            (refreshed.kind, refreshed.title_confidence, refreshed.mode),
            (plan.kind, plan.title_confidence, plan.mode)
        );
        assert_eq!(refreshed.evidence.runtime, plan.evidence.runtime);
        assert_eq!(refreshed.evidence.runtime.feature_seconds, vec![6000]);
        assert_eq!(
            refreshed.evidence.sentences.last().map(String::as_str),
            Some("the identity was made again with the answered lookups (8.1): step discdb_one, confidence 0.95")
        );
        // Decide with the refreshed plan and the late record: the identity's confidence, and the Spanish track wanted.
        let decision = crate::decision::decide(&crate::decision::DecisionInputs {
            plan: &refreshed,
            disc: &disc,
            planned: &refreshed.titles[0],
            title: disc.title(1).unwrap(),
            audio: crate::tracks::audio::AudioFacts::default(),
            subtitles: crate::tracks::subtitle::SubtitleFacts::default(),
            record: Some(&tmdb),
            library: &library,
            rip_reviews: Vec::new(),
            read_errors: Vec::new(),
            overrides: None,
            remembered_differs: false,
            missing: Vec::new(),
            folder: None,
            settings: &settings,
        })
        .unwrap();
        assert_eq!(decision.confidences.identity, 0.95);
        assert!(!decision.reviews.contains(&ReviewReason::IdentityUnknown), "{:?}", decision.reviews);
        assert_eq!(decision.audio.kept.len(), 2);
    }

    #[test]
    fn refreshing_a_remembered_identity_keeps_it() {
        let disc = one_feature("30000000000");
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = remembered_film(vec![remembered_title("00001.mpls", "1", 6000, TitleRole::Feature)]);
        let mut planned_inputs = inputs(&disc, LookupInputs { tmdb_pending: true, ..LookupInputs::default() }, &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        let plan = run(&planned_inputs);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Remembered, 1.0));
        let refreshed = refresh_identity(&plan, &LookupInputs::default(), &settings, None);
        assert_eq!((refreshed.identity.step, refreshed.identity.tmdb), (IdentityStep::Remembered, Some(movie_id(6537))));
        assert_eq!(refreshed.identity_confidence, 1.0);
        assert_eq!(refreshed.titles, plan.titles);
    }

    #[test]
    fn a_mapped_disc_without_a_fingerprint_starts_an_empty_session() {
        let log = pinned_log(CHERNOBYL_1, CHERNOBYL_1_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&log.disc, log.lookups(), &settings, &library));
        assert_eq!(plan.session, Some(SeasonSession::new(87108, 1, None)));
    }

    #[test]
    fn a_mapped_disc_joins_its_existing_season_session() {
        let log = pinned_log(FIREFLY_2, FIREFLY_2_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let sessions = [session_with(1437, 1, Some(14), FIREFLY_1_API, &[(1, 0), (2, 1), (3, 2)])];
        let mut planned_inputs = inputs(&log.disc, log.lookups(), &settings, &library);
        planned_inputs.fingerprint = Some(log.fingerprint.as_str());
        planned_inputs.sessions = &sessions;
        let plan = run(&planned_inputs);
        let first = FIREFLY_1_API.to_string();
        let second = FIREFLY_2_API.to_string();
        assert_eq!(
            plan.session,
            Some(SeasonSession {
                show_id: 1437,
                season: 1,
                discs: vec![first.clone(), second.clone()],
                assigned: vec![
                    assigned_episode(1, &first, 0),
                    assigned_episode(2, &first, 1),
                    assigned_episode(3, &first, 2),
                    assigned_episode(4, &second, 0),
                    assigned_episode(5, &second, 1),
                    assigned_episode(6, &second, 2),
                    assigned_episode(7, &second, 5),
                ],
                episode_count: Some(14),
                closed: false,
            })
        );
    }

    #[test]
    fn a_mapped_disc_whose_identity_is_not_confirmed_joins_no_session() {
        let log = pinned_log(CHERNOBYL_1, CHERNOBYL_1_API);
        // TheDiscDB's answer without its TMDb ID: TMDb is searched with its title and year (8.1), and the one plausible
        // result has another year (2018 against 2019), so the identity is step 5 (Task 4), not confirmed.
        let mut record = log.record.clone();
        record.media.as_mut().expect("the answer has media").external_ids.tmdb = None;
        let search =
            parse_search(&search_json(&[("tv", 87108, "Chernobyl", "Chernobyl", "2018-05-06")]), "search.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { discdb_by_fingerprint: Some(&record), search: Some(&search), ..log.name_only() };
        let mut planned_inputs = inputs(&log.disc, lookups, &settings, &library);
        planned_inputs.fingerprint = Some(log.fingerprint.as_str());
        let plan = run(&planned_inputs);
        assert_eq!(plan.identity.step, IdentityStep::TmdbSeveral);
        assert_eq!((plan.identity.tmdb, plan.identity_confidence), (Some(show_id(87108)), 0.50));
        assert!(plan.identity.evidence.contains(&"tv 87108 is not TheDiscDB's kind and year".to_string()));
        // TheDiscDB still maps the episodes (8.5: 0.98), but "A disc joins a session when its identity is confirmed".
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Discdb));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<u32>>(), vec![1, 8, 7]);
        assert_eq!((plan.title_confidence, plan.mode), (0.98, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityAmbiguous]);
        assert_eq!(plan.session, None);
    }

    #[test]
    fn a_new_session_takes_its_episode_count_from_the_record_and_closes_when_complete() {
        let log = pinned_log(FIREFLY_1, FIREFLY_1_API);
        let episodes: &[(u32, &str, Option<u32>)] =
            &[(1, "Serenity", Some(86)), (2, "The Train Job", Some(43)), (3, "Bushwhacked", Some(43))];
        let text = tmdb_tv_json(1437, "Firefly", "2002-09-20", "en", &[(1, episodes)]);
        let record = parse_tv(&text, "tv.json").unwrap();
        let count = record.season(1).and_then(|season| season.episode_count);
        assert_eq!(count, Some(3));
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let mut lookups = log.lookups();
        lookups.record = Some(&record);
        let mut planned_inputs = inputs(&log.disc, lookups, &settings, &library);
        planned_inputs.fingerprint = Some(log.fingerprint.as_str());
        let plan = run(&planned_inputs);
        let session = plan.session.expect("the disc joins season 1");
        assert_eq!(session.episode_count, count);
        assert_eq!(session.assigned.len(), 3);
        assert!(session.closed, "every episode of the season is assigned");
    }

    #[test]
    fn a_pending_lookup_is_recorded_and_planning_proceeds_on_structure() {
        let log = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { discdb_pending: true, tmdb_pending: true, ..log.name_only() };
        let plan = run(&inputs(&log.disc, lookups, &settings, &library));
        assert!(plan.identity.lookup_pending);
        assert_eq!(plan.identity.step, IdentityStep::Nothing);
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
        assert_eq!(plan.titles, vec![planned("t00-00001", 0, feature(None), 6073, 67_757_930_496, Some("00001.mpls"))]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        // The sentence says the lookup is pending, not that TheDiscDB gave no record.
        assert!(plan
            .evidence
            .sentences
            .contains(&"the TheDiscDB lookup is pending: the titles are planned from the scan".to_string()));
        assert!(!plan.evidence.sentences.iter().any(|sentence| sentence.starts_with("TheDiscDB gave no record")));
        let unanswered = run(&inputs(&log.disc, log.name_only(), &settings, &library));
        assert!(unanswered
            .evidence
            .sentences
            .contains(&"TheDiscDB gave no record: the titles are planned from the scan".to_string()));
    }

    #[test]
    fn a_thediscdb_record_by_disc_id_alone_plans_like_one_by_fingerprint() {
        let log = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { discdb_by_disc_id: Some(&log.record), ..log.name_only() };
        let plan = run(&inputs(&log.disc, lookups, &settings, &library));
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::DiscdbOne, 0.95));
        assert_eq!(plan.evidence.title_rule, Some(TitleRule::Database));
        assert_eq!(plan.titles, vec![planned("t00-00001", 0, feature(None), 6073, 67_757_930_496, Some("00001.mpls"))]);
        assert_eq!(plan.title_confidence, 0.98);
    }

    #[test]
    fn thediscdb_by_disc_id_and_fingerprint_gives_0_99() {
        let log = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { discdb_by_disc_id: Some(&log.record), ..log.lookups() };
        let mut planned_inputs = inputs(&log.disc, lookups, &settings, &library);
        planned_inputs.disc_id = Some("0123456789ABCDEF0123456789ABCDEF01234567");
        let plan = run(&planned_inputs);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::DiscdbBoth, 0.99));
        assert_eq!(plan.title_confidence, 0.98);
        assert!(plan.evidence.sentences.contains(&"disc ID 0123456789ABCDEF0123456789ABCDEF01234567".to_string()));
    }

    #[test]
    fn a_lone_theatrical_cut_is_named_when_the_library_folder_holds_an_edition_named_file() {
        let log = pinned_log(SMILE, SMILE_API);
        let settings = Settings::default();
        let library = LibraryFacts { folder_has_edition_named_file: true, ..LibraryFacts::default() };
        let plan = run(&inputs(&log.disc, log.lookups(), &settings, &library));
        assert_eq!(plan.titles[0].role, feature(Some("Theatrical Cut")));
    }

    #[test]
    fn an_earlier_filed_copy_names_the_cut_the_same_way() {
        let log = pinned_log(EXPENDABLES, EXPENDABLES_API);
        let settings = Settings::default();
        let library = LibraryFacts {
            earlier_edition_names: BTreeMap::from([("unrated cut".to_string(), "Unrated".to_string())]),
            ..LibraryFacts::default()
        };
        let plan = run(&inputs(&log.disc, log.lookups(), &settings, &library));
        assert_eq!(plan.titles[0].role, feature(Some("Unrated")));
    }

    #[test]
    fn a_database_identity_takes_its_original_language_from_the_tmdb_record() {
        let log = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API);
        // A synthetic record for TheDiscDB's TMDb ID with a Spanish original language (TMDb's documented shape).
        let text = tmdb_movie_json(245891, "John Wick", "John Wick", "2014-10-22", "es", Some(101));
        let record = parse_movie(&text, "movie.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { record: Some(&record), ..log.lookups() };
        let plan = run(&inputs(&log.disc, lookups, &settings, &library));
        assert_eq!(plan.identity.step, IdentityStep::DiscdbOne);
        assert_eq!(plan.wanted, wanted_languages(Some("es")));
        assert_eq!(plan.titles[0].title, 0);
    }

    #[test]
    fn a_disc_without_titles_cannot_be_planned() {
        let disc = disc_of(&scan_text(BLURAY, &[]));
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        assert_eq!(
            plan(&inputs(&disc, LookupInputs::default(), &settings, &library)),
            Err("the scan lists no title, so there is nothing to plan".to_string())
        );
    }

    #[test]
    fn the_plan_document_round_trips_through_json_in_field_order() {
        let plan = pinned_log(CHERNOBYL_1, CHERNOBYL_1_API).plan();
        let value = serde_json::to_value(&plan).unwrap();
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "identity",
                "kind",
                "kind_source",
                "titles",
                "mode",
                "identity_confidence",
                "title_confidence",
                "reviews",
                "notes",
                "wanted",
                "session",
                "evidence"
            ]
        );
        assert_eq!(value["kind"], json!("tv"));
        assert_eq!(value["mode"], json!("direct"));
        assert_eq!(value["titles"][0]["key"], json!("t00-00801"));
        assert_eq!(value["titles"][0]["role"]["role"], json!("episode"));
        assert_eq!(
            serde_json::to_value(&plan.titles[0].role).unwrap(),
            json!({"role": "episode", "season": 1, "episodes": [1], "name": "1.23.45"})
        );
        assert_eq!(
            serde_json::to_value(feature(None)).unwrap(),
            json!({"role": "feature", "edition": null, "theatrical": true})
        );
        assert_eq!(serde_json::from_value::<Plan>(value).unwrap(), plan);
    }

    use crate::remembered::{RememberedTitle, TitleOverrideEntry, TitleRole};

    /// A remembered title of a Blu-ray (attribute 16, segment map, seconds, role).
    fn remembered_title(playlist: &str, segments: &str, seconds: u32, role: TitleRole) -> RememberedTitle {
        RememberedTitle {
            source_file: Some(playlist.to_string()),
            dvd_title: None,
            segment_map: segments.to_string(),
            seconds,
            role,
            streams: None,
            audio: Vec::new(),
            subtitles: Vec::new(),
        }
    }

    /// A remembered decision for the film TMDb 6537 with these titles and no track overrides.
    fn remembered_film(titles: Vec<RememberedTitle>) -> Remembered {
        Remembered { fingerprint: "FP".to_string(), tmdb: movie_id(6537), titles, by: None, keep: None }
    }

    /// One feature without Java: 100 minutes, playlist 00001.mpls, segment map 1, this size ("" leaves it out).
    fn one_feature(size: &str) -> Disc {
        made_disc(false, "ONE_FEATURE", &[made(1, "1:40:00", "16", "00001.mpls", "1", size, "", ENG)])
    }

    #[test]
    fn a_remembered_decision_sets_identity_and_title_confidence_to_1_00() {
        let disc = two_rivals();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = remembered_film(vec![remembered_title("00002.mpls", "2", 2820, TitleRole::Feature)]);
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        let plan = run(&planned_inputs);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Remembered, 1.00));
        assert_eq!(plan.identity.tmdb, Some(movie_id(6537)));
        assert_eq!(
            plan.titles,
            vec![PlannedTitle {
                remembered: true,
                ..planned("t00-00002", 2, feature(None), 2820, 3_000_000_000, Some("00002.mpls"))
            }]
        );
        assert_eq!((plan.title_confidence, plan.mode), (1.00, Mode::Direct));
        // The structure's multiple_features went with the planned titles; the remembered identity raises nothing.
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());

        // A remembered title that matches no scan title (its duration is 820 s off) leaves the planned titles.
        let elsewhere = remembered_film(vec![remembered_title("00002.mpls", "2", 2000, TitleRole::Feature)]);
        planned_inputs.remembered = Some(&elsewhere);
        let plan = run(&planned_inputs);
        assert_eq!(plan.identity_confidence, 1.00);
        assert_eq!(plan.titles.len(), 2);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::MultipleFeatures]);
    }

    /// The plan of `disc` with this remembered file, under today's rules with this answer about the versions.
    fn plan_after(disc: &Disc, file: &Remembered, cuts: Cuts) -> Plan {
        let keep = Keep { cuts: Some(cuts), ..todays_answers() };
        let (settings, library) = (Settings { keep: Some(keep), ..Settings::default() }, LibraryFacts::default());
        let mut planned_inputs = inputs(disc, LookupInputs::default(), &settings, &library);
        planned_inputs.remembered = Some(file);
        run(&planned_inputs)
    }

    /// KP3-R11: a list that only the rules chose does not outlive the answers it was made under, and one without a mark
    /// only as long as it cannot be several versions that `cuts` now leaves out. The identity stays.
    #[test]
    fn titles_only_the_rules_chose_are_planned_again() {
        use crate::remembered::By;
        const PLANNED: &str =
            "the titles of the earlier rip followed answers that have changed: the titles are planned";
        let disc = two_rivals();
        let one = || vec![remembered_title("00002.mpls", "2", 2820, TitleRole::Feature)];
        let director_s = TitleRole::Cut { edition: "Director's Cut".to_string() };
        let two = || [one(), vec![remembered_title("00001.mpls", "1", 3000, director_s.clone())]].concat();
        // Whether the plan takes the file's titles.
        let taken = |file: &Remembered, cuts: Cuts| {
            let plan = plan_after(&disc, file, cuts);
            assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::Remembered, Some(movie_id(6537))));
            let planned = plan.evidence.sentences.iter().any(|sentence| sentence == PLANNED);
            let remembered = plan.titles.iter().all(|title| title.remembered);
            assert_eq!(planned, !remembered, "{:?}", plan.evidence.sentences);
            remembered
        };
        let made_under = |cuts: Cuts, by: By| Remembered {
            by: Some(by),
            keep: Some(Keep { cuts: Some(cuts), ..todays_answers() }),
            ..remembered_film(one())
        };
        assert!(taken(&made_under(Cuts::Longest, By::Rules), Cuts::Longest));
        assert!(!taken(&made_under(Cuts::Longest, By::Rules), Cuts::Every));
        assert!(taken(&made_under(Cuts::Longest, By::User), Cuts::Every));
        // Without a mark.
        assert!(!taken(&remembered_film(two()), Cuts::Longest));
        assert!(taken(&remembered_film(two()), Cuts::Every));
        assert!(taken(&remembered_film(one()), Cuts::Longest));
    }

    /// KP3-E13: a list without a mark that the plan took stays without one in the next file, which has a group, since
    /// nobody knows who chose it. So a later answer about the versions still counts. Once the user was asked about a
    /// title, the list is the user's.
    #[test]
    fn a_list_without_a_mark_stays_without_one_in_the_next_file() {
        use crate::decision::{remember, Made};
        use crate::remembered::By;
        let disc = two_rivals();
        let director_s = TitleRole::Cut { edition: "Director's Cut".to_string() };
        let old = remembered_film(vec![
            remembered_title("00002.mpls", "2", 2820, TitleRole::Feature),
            remembered_title("00001.mpls", "1", 3000, director_s),
        ]);
        let plan = plan_after(&disc, &old, Cuts::Every);
        assert_eq!(plan.titles.iter().filter(|title| title.remembered).count(), 2);
        let every = Keep { cuts: Some(Cuts::Every), ..todays_answers() };
        let next = |asked: &[&str]| {
            let asked = asked.iter().map(|id| id.to_string()).collect();
            let made = Made { earlier: Some(&old), keep: Some(&every), asked, ..Made::default() };
            remember("FP", &disc, &plan, &[], &Overrides::default(), &made).unwrap()
        };
        // A track that was asked about says nothing of the titles.
        let unmarked = next(&["t00-00001 audio 1"]);
        assert_eq!((unmarked.by, &unmarked.keep, unmarked.titles.len()), (None, &Some(every.clone()), 2));
        let taken = |file: &Remembered, cuts| plan_after(&disc, file, cuts).titles.iter().all(|title| title.remembered);
        assert!(taken(&unmarked, Cuts::Every));
        assert!(!taken(&unmarked, Cuts::Longest));
        let users = next(&["t00-00001 title"]);
        assert_eq!(users.by, Some(By::User));
        assert!(taken(&users, Cuts::Longest));
    }

    #[test]
    fn the_owners_assign_titles_win_over_a_remembered_decision() {
        let disc = two_rivals();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = remembered_film(vec![remembered_title("00002.mpls", "2", 2820, TitleRole::Feature)]);
        let overrides = Overrides {
            titles: vec![TitleOverrideEntry { title: 1, role: TitleRole::Cut { edition: "Director's Cut".to_string() } }],
            ..Overrides::default()
        };
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        planned_inputs.overrides = Some(&overrides);
        let plan = run(&planned_inputs);
        assert_eq!(
            plan.titles,
            vec![PlannedTitle {
                remembered: true,
                ..planned("t00-00001", 1, feature(Some("Director's Cut")), 3000, 4_000_000_000, Some("00001.mpls"))
            }]
        );
        assert_eq!(plan.title_confidence, 1.00);
        // Set identity was not used: the identity is the remembered one.
        assert_eq!(plan.identity.step, IdentityStep::Remembered);
    }

    #[test]
    fn remembered_cuts_are_named_as_editions() {
        let disc = two_rivals();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = remembered_film(vec![
            remembered_title("00001.mpls", "1", 3000, TitleRole::Cut { edition: "Extended Cut".to_string() }),
            remembered_title("00002.mpls", "2", 2820, TitleRole::Feature),
        ]);
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        let plan = run(&planned_inputs);
        // 8.4: the theatrical cut is named beside another cut.
        assert_eq!(
            plan.titles.iter().map(|planned| (planned.key.as_str(), planned.role.clone())).collect::<Vec<_>>(),
            vec![("t00-00001", feature(Some("Extended Cut"))), ("t01-00002", feature(Some("Theatrical Cut")))]
        );
        assert!(plan.titles.iter().all(|planned| planned.remembered && !planned.suggested));
    }

    #[test]
    fn a_remembered_decision_that_matches_only_some_of_its_titles_leaves_the_planned_titles() {
        let disc = two_rivals();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        // The cut matches title 1 (00001.mpls, segment map 1, 3000 s); the feature's 2000 s are 820 s from title 2's.
        let remembered = remembered_film(vec![
            remembered_title("00001.mpls", "1", 3000, TitleRole::Cut { edition: "Extended Cut".to_string() }),
            remembered_title("00002.mpls", "2", 2000, TitleRole::Feature),
        ]);
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        let plan = run(&planned_inputs);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Remembered, 1.00));
        // Spec 5: the decision covers the scan only when every title it keeps matches; taken at 1.00 it would make a
        // Direct job that silently leaves the other cut out (8.8 "Limits of D1"). The titles are planned instead.
        assert_eq!(plan.titles.len(), 2);
        assert!(plan.titles.iter().all(|planned| !planned.remembered));
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::MultipleFeatures]);
        assert!(plan
            .evidence
            .sentences
            .contains(&"the remembered decision matches only 1 of its 2 titles: the titles are planned".to_string()));
    }

    #[test]
    fn ignored_and_unknown_assigned_titles_are_left_out() {
        let disc = two_rivals();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides {
            titles: vec![
                TitleOverrideEntry { title: 1, role: TitleRole::Ignored },
                TitleOverrideEntry { title: 2, role: TitleRole::Feature },
                TitleOverrideEntry { title: 9, role: TitleRole::Feature },
            ],
            ..Overrides::default()
        };
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        let plan = run(&planned_inputs);
        assert_eq!(
            plan.titles,
            vec![PlannedTitle {
                remembered: true,
                ..planned("t00-00002", 2, feature(None), 2820, 3_000_000_000, Some("00002.mpls"))
            }]
        );
        assert!(plan.evidence.sentences.contains(&"title 1 is ignored".to_string()));
        assert!(plan.evidence.sentences.contains(&"assigned title 9 is not in the scan and is left out".to_string()));
    }

    #[test]
    fn set_identity_sets_identity_confidence_to_1_00_and_leaves_the_title_reviews() {
        let disc = two_rivals();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        let plan = run(&planned_inputs);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Reviewed, 1.00));
        assert_eq!((plan.identity.tmdb, plan.identity.review), (Some(movie_id(6537)), None));
        // Set identity covers the identity only (8.8): the titles stay ambiguous.
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::MultipleFeatures]);
    }

    #[test]
    fn assigned_episodes_make_a_tv_plan_that_joins_the_season_session() {
        let disc = two_rivals();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides {
            identity: Some(show_id(99)),
            titles: vec![
                TitleOverrideEntry { title: 1, role: TitleRole::Episodes { season: 2, episodes: vec![1] } },
                TitleOverrideEntry { title: 2, role: TitleRole::Episodes { season: 2, episodes: vec![2, 3] } },
            ],
            ..Overrides::default()
        };
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        planned_inputs.fingerprint = Some("FP");
        let plan = run(&planned_inputs);
        // two_rivals is a movie by the 8.2 default; the owner's show identity makes it TV first (phase 4 design, part
        // 10), so the assigned episodes do not change the kind.
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Owner));
        let owner_sentence = "the disc is TV: the owner's identity gives the kind (phase 4 design, part 10)";
        let owner_sentence = owner_sentence.to_string();
        assert!(plan.evidence.sentences.contains(&owner_sentence), "{:?}", plan.evidence.sentences);
        assert!(!plan.evidence.sentences.contains(&"the assigned titles make the disc TV".to_string()));
        // Without the identity, the assigned episodes change the kind, and a sentence says so.
        let roles_only = Overrides { identity: None, ..overrides.clone() };
        let mut without_identity = inputs(&disc, LookupInputs::default(), &settings, &library);
        without_identity.overrides = Some(&roles_only);
        let unnamed = run(&without_identity);
        assert_eq!((unnamed.kind, unnamed.kind_source), (Kind::Tv, KindSource::Default));
        assert!(unnamed.evidence.sentences.contains(&"the assigned titles make the disc TV".to_string()));
        assert_eq!(
            plan.titles,
            vec![
                PlannedTitle {
                    remembered: true,
                    ..planned("t00-00001", 1, episode(Some(2), &[1], None), 3000, 4_000_000_000, Some("00001.mpls"))
                },
                PlannedTitle {
                    remembered: true,
                    ..planned("t01-00002", 2, episode(Some(2), &[2, 3], None), 2820, 3_000_000_000, Some("00002.mpls"))
                },
            ]
        );
        assert_eq!((plan.identity_confidence, plan.title_confidence, plan.mode), (1.00, 1.00, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
        assert_eq!(
            plan.session,
            Some(SeasonSession {
                show_id: 99,
                season: 2,
                discs: vec!["FP".to_string()],
                assigned: vec![assigned_episode(1, "FP", 1), assigned_episode(2, "FP", 2), assigned_episode(3, "FP", 2)],
                episode_count: None,
                closed: false,
            })
        );
    }

    #[test]
    fn assigned_episodes_join_the_season_session_even_under_an_unconfirmed_search_identity() {
        // SR7: owner-assigned episodes join or create the season session whatever the identity step, since the owner
        // assigned them (8.5 joins a disc "when its identity is confirmed"); only an unmapped disc needs a confirmed
        // identity to be attached.
        let disc = episodes_disc("SHOW", false);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_search();
        let record = show_record(2);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides {
            titles: (1..=3)
                .map(|title| TitleOverrideEntry { title, role: TitleRole::Episodes { season: 2, episodes: vec![title] } })
                .collect(),
            ..Overrides::default()
        };
        let mut planned_inputs = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        planned_inputs.fingerprint = Some("FP");
        let plan = run(&planned_inputs);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::TmdbOne, 0.90));
        assert_eq!(plan.kind, Kind::Tv);
        assert!(plan.titles.iter().all(|title| title.remembered), "{:?}", plan.titles);
        assert_eq!(
            plan.session,
            Some(SeasonSession {
                show_id: 99,
                season: 2,
                discs: vec!["FP".to_string()],
                assigned: vec![assigned_episode(1, "FP", 1), assigned_episode(2, "FP", 2), assigned_episode(3, "FP", 3)],
                episode_count: Some(6),
                closed: false,
            })
        );

        // The same assignment with no search and no record names no show, so there is no session to join.
        let mut unidentified = inputs(&disc, LookupInputs { name: name.as_ref(), ..LookupInputs::default() }, &settings, &library);
        unidentified.overrides = Some(&overrides);
        unidentified.fingerprint = Some("FP");
        assert_eq!(run(&unidentified).session, None);
    }

    #[test]
    fn an_assigned_cut_named_theatrical_version_is_flagged_theatrical() {
        let role = TitleRole::Cut { edition: "Theatrical Version".to_string() };
        assert_eq!(
            assigned_feature(1, &role),
            Some(Feature {
                title: 1,
                edition: Some("Theatrical Version".to_string()),
                theatrical: true,
                siblings: Vec::new(),
                unpicked: Vec::new(),
            })
        );
    }

    #[test]
    fn set_identity_attaches_an_unmapped_disc_to_its_season_session_without_episodes() {
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides { identity: Some(show_id(99)), ..Overrides::default() };
        let sessions = [session_with(99, 2, None, "EARLIER", &[(1, 7), (2, 8), (3, 9)])];
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let mut planned_inputs = inputs(&disc, lookups, &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        planned_inputs.fingerprint = Some("FP");
        planned_inputs.sessions = &sessions;
        let plan = run(&planned_inputs);
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Reviewed, 1.00));
        // The suggestions continue the session (8.5) and stay suggestions until review assigns them.
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, Some(2), &[4], None),
                suggested("t01-00002", 2, Some(2), &[5], None),
                suggested("t02-00003", 3, Some(2), &[6], None),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::TvUnmapped]);
        // Spec 11 Set identity "attaches the disc to a season session": the disc is recorded, no episode is assigned.
        let earlier = "EARLIER".to_string();
        assert_eq!(
            plan.session,
            Some(SeasonSession {
                show_id: 99,
                season: 2,
                discs: vec![earlier.clone(), "FP".to_string()],
                assigned: vec![
                    assigned_episode(1, &earlier, 7),
                    assigned_episode(2, &earlier, 8),
                    assigned_episode(3, &earlier, 9),
                ],
                episode_count: None,
                closed: false,
            })
        );
        assert!(plan
            .evidence
            .sentences
            .contains(&"the disc is attached to season session 99-s02.json until review assigns its episodes".to_string()));
    }

    #[test]
    fn the_reviewed_season_fills_planned_episodes_without_one() {
        let disc = episodes_disc("SHOW_D1", false);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides { season: Some(5), ..Overrides::default() };
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let mut planned_inputs = inputs(&disc, lookups, &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        let plan = run(&planned_inputs);
        assert_eq!(
            plan.titles,
            vec![
                suggested("t00-00001", 1, Some(5), &[1], None),
                suggested("t01-00002", 2, Some(5), &[2], None),
                suggested("t02-00003", 3, Some(5), &[3], None),
            ]
        );
        // The season answers review's question; the episodes are still suggestions.
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped]);
    }

    #[test]
    fn a_structural_feature_far_from_the_tmdb_runtime_is_held_at_0_60() {
        let disc = one_feature("30000000000");
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let overrides = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };

        // 8.3 rule 4: 100 minutes against TMDb's 120 is 16.7% off.
        let far = orphanage_record("en", Some(120));
        let lookups = LookupInputs { record: Some(&far), ..LookupInputs::default() };
        let mut planned_inputs = inputs(&disc, lookups, &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        let plan = run(&planned_inputs);
        assert_eq!(plan.identity.step, IdentityStep::Reviewed);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::TitleAmbiguous]);

        // 105 minutes: 4.8% off, within rule 4's 10%.
        let near = orphanage_record("en", Some(105));
        let lookups = LookupInputs { record: Some(&near), ..LookupInputs::default() };
        let mut planned_inputs = inputs(&disc, lookups, &settings, &library);
        planned_inputs.overrides = Some(&overrides);
        let plan = run(&planned_inputs);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, Vec::<ReviewReason>::new());
    }

    /// Spanish audio only (Dolby Digital 5.1).
    const SPA: &[&[(u32, &str)]] = &[SPA_AC3];

    /// Two 100-minute rival features without Java whose segment maps differ by 0.25 (8.3 rule 3.6): each group has
    /// one title, so rule 3.4 picks in both, and the plan is 0.60 with title_ambiguous.
    fn two_rival_cuts() -> Disc {
        made_disc(
            false,
            "TWO_CUTS",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1,2,3,4,5,6,7,8", "30000000000", "", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "1,2,3,4,5,6,7,9", "31000000000", "", ENG),
            ],
        )
    }

    /// One rival group of three 100-minute titles on segment map 1, without Java: titles 1 and 2 have chapters and
    /// different audio (English, Spanish), so rule 3.4 cannot pick between them; title 3 has no chapters.
    fn three_in_one_group() -> Disc {
        made_disc(
            false,
            "ONE_GROUP",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "1", "31000000000", "", SPA),
                made(3, "1:40:00", "0", "00003.mpls", "1", "32000000000", "", ENG),
            ],
        )
    }

    #[test]
    fn two_rival_cuts_are_both_planned_for_a_direct_rip() {
        let disc = two_rival_cuts();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!(plan.evidence.rivals.len(), 2);
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00001", 1, cut(None), 6000, 30_000_000_000, Some("00001.mpls")),
                planned("t01-00002", 2, cut(None), 6000, 31_000_000_000, Some("00002.mpls")),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, 2 candidate titles (limit 4): Direct mode for all of them (8.8)")
        );
    }

    #[test]
    fn a_group_rule_3_4_could_not_pick_lists_its_other_titles_after_its_pick() {
        let disc = three_in_one_group();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        let groups: Vec<Vec<u32>> = plan.evidence.groups.iter().map(|group| group.titles.clone()).collect();
        assert_eq!(groups, vec![vec![1, 2, 3]]);
        // The pick, title 1, then title 2, which was still in the running, with the pick's role. Title 3 has no
        // chapters, so rule 3.4 set it aside before it failed to pick (question 2): it is not a candidate.
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00001", 1, feature(None), 6000, 30_000_000_000, Some("00001.mpls")),
                planned("t01-00002", 2, feature(None), 6000, 31_000_000_000, Some("00002.mpls")),
            ]
        );
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, 2 candidate titles (limit 4): Direct mode for all of them (8.8)")
        );
    }

    #[test]
    fn five_candidates_plan_copy_mode_with_the_plans_own_titles() {
        // Five rival groups of 130 minutes (longer than an episode, so 8.2 says movie) whose segments share nothing.
        let playlists: Vec<String> = (1..=5).map(|number| format!("{number:05}.mpls")).collect();
        let segments: Vec<String> = (1..=5).map(|number| number.to_string()).collect();
        let titles: Vec<Made<'_>> = (0..5)
            .map(|index| {
                made(index as u32 + 1, "2:10:00", "20", &playlists[index], &segments[index], "40000000000", "", ENG)
            })
            .collect();
        let disc = made_disc(false, "FIVE_CUTS", &titles);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!(plan.kind, Kind::Movie);
        let expected: Vec<PlannedTitle> = (0..5)
            .map(|index| {
                let key = format!("t{index:02}-{:05}", index + 1);
                planned(&key, index as u32 + 1, cut(None), 7800, 40_000_000_000, Some(playlists[index].as_str()))
            })
            .collect();
        assert_eq!(plan.titles, expected);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Copy));
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, 5 candidate titles (limit 4): whole-disc copy mode (6.3)")
        );
    }

    #[test]
    fn direct_candidates_max_0_copies_every_film_below_the_threshold() {
        let none = Settings { direct_candidates_max: 0, ..Settings::default() };
        let library = LibraryFacts::default();

        let disc = two_rival_cuts();
        let plan = run(&inputs(&disc, LookupInputs::default(), &none, &library));
        assert_eq!((plan.title_confidence, plan.mode, plan.titles.len()), (0.60, Mode::Copy, 2));
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, 2 candidate titles (limit 0): whole-disc copy mode (6.3)")
        );

        // A plan in copy mode lists its whole candidate set (T36-R7): the pick, then the title still in the running.
        let disc = three_in_one_group();
        let plan = run(&inputs(&disc, LookupInputs::default(), &none, &library));
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Copy));
        assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), vec![1, 2]);

        // One feature held by rule 4: one candidate, Direct by default and Copy with 0.
        let disc = one_feature("30000000000");
        let overrides = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };
        let far = orphanage_record("en", Some(120));
        let default = Settings::default();
        let direct = "title confidence 0.60, 1 candidate title (limit 4): Direct mode for all of them (8.8)";
        let copy = "title confidence 0.60, 1 candidate title (limit 0): whole-disc copy mode (6.3)";
        for (settings, expected, sentence) in [(&default, Mode::Direct, direct), (&none, Mode::Copy, copy)] {
            let lookups = LookupInputs { record: Some(&far), ..LookupInputs::default() };
            let mut planned_inputs = inputs(&disc, lookups, settings, &library);
            planned_inputs.overrides = Some(&overrides);
            let plan = run(&planned_inputs);
            assert_eq!((plan.title_confidence, plan.mode, plan.titles.len()), (0.60, expected, 1));
            assert_eq!(plan.evidence.sentences.last().map(String::as_str), Some(sentence));
        }

        // At or above the threshold the limit does not count.
        let disc = one_feature("30000000000");
        let plan = run(&inputs(&disc, LookupInputs::default(), &none, &library));
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.85: Direct mode (6.2)")
        );
    }

    #[test]
    fn a_plan_with_no_candidate_is_copy_mode() {
        // One 100-second title: shorter than minlength_s, so nothing passes the candidate filter and rule 3 plans no
        // feature.
        let disc = made_disc(false, "SHORT", &[made(1, "0:01:40", "0", "00001.mpls", "1", "100000000", "", ENG)]);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!(plan.evidence.candidates, Vec::<u32>::new());
        assert_eq!(plan.titles, Vec::<PlannedTitle>::new());
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Copy));
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, 0 candidate titles (limit 4): whole-disc copy mode (6.3)")
        );
    }

    #[test]
    fn an_unmapped_tv_disc_is_planned_for_a_direct_rip() {
        // The disc of an_unmapped_tv_disc_is_suggested_by_runtime_at_0_60_with_tv_unmapped.
        let disc = episodes_disc("SHOW_S2_D1", true);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = run(&inputs(&disc, lookups, &settings, &library));
        assert_eq!(plan.kind, Kind::Tv);
        assert_eq!(plan.titles.len(), 3);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(
            plan.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, a TV disc: Direct mode for every planned title (8.8)")
        );
    }

    #[test]
    fn assigned_titles_are_never_widened() {
        // A remembered decision that names title 1 of the group rule 3.4 cannot decide: the plan lists title 1 alone.
        let disc = three_in_one_group();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = remembered_film(vec![remembered_title("00001.mpls", "1", 6000, TitleRole::Feature)]);
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        let plan = run(&planned_inputs);
        assert_eq!(
            plan.titles,
            vec![PlannedTitle {
                remembered: true,
                ..planned("t00-00001", 1, feature(None), 6000, 30_000_000_000, Some("00001.mpls"))
            }]
        );
        assert_eq!((plan.title_confidence, plan.mode), (1.00, Mode::Direct));
    }

    /// The first plan of `two_rival_cuts`: both titles ripped as unnamed rivals at 0.60, with no identity (T34-R2).
    fn two_cuts_first_plan(disc: &Disc) -> Plan {
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        run(&inputs(disc, LookupInputs::default(), &settings, &library))
    }

    /// The plan of `disc` made again from `earlier` with the owner's `answers` (T34-R6).
    fn made_again(disc: &Disc, earlier: &Plan, answers: &Overrides) -> Result<Plan, String> {
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let mut again = inputs(disc, LookupInputs::default(), &settings, &library);
        again.overrides = Some(answers);
        again.earlier = Some(earlier);
        plan(&again)
    }

    /// Answers that give these title roles, in the order given.
    fn title_roles(roles: &[(u32, TitleRole)]) -> Overrides {
        Overrides {
            titles: roles
                .iter()
                .map(|(title, role)| TitleOverrideEntry { title: *title, role: role.clone() })
                .collect(),
            ..Overrides::default()
        }
    }

    fn extended_cut() -> TitleRole {
        TitleRole::Cut { edition: "Extended Cut".to_string() }
    }

    /// What a ripped title keeps whatever the answers say: its key, scan title, length, size and source file.
    fn ripped_facts(plan: &Plan) -> Vec<(String, u32, Option<u32>, Option<u64>, Option<String>)> {
        plan.titles
            .iter()
            .map(|title| (title.key.clone(), title.title, title.seconds, title.size, title.source_file.clone()))
            .collect()
    }

    #[test]
    fn a_plan_made_again_keeps_every_ripped_titles_key_and_order() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        // The answers name title 2 before title 1.
        let answers = title_roles(&[(2, TitleRole::Feature), (1, extended_cut())]);
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!(ripped_facts(&again), ripped_facts(&first));
        assert_eq!(
            ripped_facts(&first),
            vec![
                ("t00-00001".to_string(), 1, Some(6000), Some(30_000_000_000), Some("00001.mpls".to_string())),
                ("t01-00002".to_string(), 2, Some(6000), Some(31_000_000_000), Some("00002.mpls".to_string())),
            ]
        );
        // With title 1 not wanted, a plan made anew would key title 2 t00; made again it keeps t01.
        let answers = title_roles(&[(1, TitleRole::Ignored), (2, TitleRole::Feature)]);
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!(ripped_facts(&again), ripped_facts(&first));
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let mut anew = inputs(&disc, LookupInputs::default(), &settings, &library);
        anew.overrides = Some(&answers);
        assert_eq!(run(&anew).titles.iter().map(|title| title.key.as_str()).collect::<Vec<_>>(), vec!["t00-00002"]);
    }

    #[test]
    fn title_roles_give_names_and_a_title_confidence_of_1_00() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        let answers = title_roles(&[(1, TitleRole::Feature), (2, extended_cut())]);
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!(
            again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(),
            vec![
                PlannedRole::Feature { edition: Some("Theatrical Cut".to_string()), theatrical: true },
                PlannedRole::Feature { edition: Some("Extended Cut".to_string()), theatrical: false },
            ]
        );
        assert!(again.titles.iter().all(|title| title.remembered && !title.suggested));
        assert_eq!(again.title_confidence, 1.00);
        assert!(!again.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", again.reviews);
        // The title reasons are gone; the identity's stay.
        assert_eq!(again.reviews, vec![ReviewReason::IdentityUnknown]);
        assert_eq!(
            again.evidence.sentences.last().map(String::as_str),
            Some("the plan was made again after the rip: every ripped title keeps its key (phase 3 design, part 6.5)")
        );
    }

    #[test]
    fn an_ignored_title_stays_in_the_plan_as_not_wanted() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        let answers = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Ignored)]);
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!(again.titles.len(), 2);
        assert_eq!((again.titles[1].key.as_str(), &again.titles[1].role), ("t01-00002", &PlannedRole::NotWanted));
        let wanted: Vec<&str> = again.wanted_titles().map(|title| title.key.as_str()).collect();
        assert_eq!(wanted, vec!["t00-00001"]);
        // The one wanted feature is the lone theatrical cut, so it has no edition name (8.4).
        assert_eq!(again.titles[0].role, PlannedRole::Feature { edition: None, theatrical: true });
        // Spelt as T34-R5 writes it.
        assert_eq!(serde_json::to_value(&PlannedRole::NotWanted).unwrap(), json!({"role": "not_wanted"}));
        let read: PlannedRole = serde_json::from_value(json!({"role": "not_wanted"})).unwrap();
        assert_eq!(read, PlannedRole::NotWanted);
    }

    #[test]
    fn an_identity_alone_keeps_the_roles_and_the_title_confidence() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        assert!(first.reviews.contains(&ReviewReason::IdentityUnknown), "{:?}", first.reviews);
        let answers = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!((again.identity.step, again.identity_confidence), (IdentityStep::Reviewed, 1.00));
        assert_eq!(again.identity.tmdb, Some(movie_id(6537)));
        assert_eq!(again.titles, first.titles);
        assert_eq!(again.title_confidence, first.title_confidence);
        assert!(again.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", again.reviews);
        assert!(!again.reviews.contains(&ReviewReason::IdentityUnknown), "{:?}", again.reviews);
        // T34-R6: the plan made again holds no sentence of refresh_identity.
        assert!(!again.evidence.sentences.iter().any(|sentence| sentence.starts_with(REFRESHED_IDENTITY)));
    }

    #[test]
    fn a_plan_made_again_keeps_the_mode_and_the_notes_and_takes_the_owners_kind() {
        let disc = two_rival_cuts();
        // An earlier plan whose mode, kind, notes and season session the usual work would not give.
        let mut earlier = two_cuts_first_plan(&disc);
        earlier.mode = Mode::Copy;
        earlier.kind = Kind::Tv;
        earlier.kind_source = KindSource::SeasonMarker;
        earlier.notes.push(Noted { note: Note::DirectModeFallback, stream: None, detail: "made up".to_string() });
        earlier.session = Some(SeasonSession::new(99, 1, None));
        let identity = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };
        let roles = title_roles(&[(1, TitleRole::Feature), (2, extended_cut())]);
        let mixed = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Episodes { season: 1, episodes: vec![1] })]);
        // T43-R16: an identity answer with no title role, or film roles, make the plan a film, from the owner; a mix
        // of film and episode roles keeps the earlier kind. The session is the fresh plan's only with an identity
        // or a season answer.
        let cases = [
            (identity, Kind::Movie, KindSource::Owner, None),
            (roles, Kind::Movie, KindSource::Owner, earlier.session.clone()),
            (mixed, Kind::Tv, KindSource::SeasonMarker, earlier.session.clone()),
        ];
        for (answers, kind, source, session) in cases {
            let again = made_again(&disc, &earlier, &answers).unwrap();
            assert_eq!((again.mode, again.kind, again.kind_source), (Mode::Copy, kind, source));
            assert_eq!(again.notes, earlier.notes);
            assert_eq!(again.session, session);
        }
    }

    #[test]
    fn making_the_plan_again_twice_gives_the_same_plan() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        let made_again_sentence =
            "the plan was made again after the rip: every ripped title keeps its key (phase 3 design, part 6.5)";
        let identity = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };
        let roles = title_roles(&[(1, TitleRole::Feature), (2, extended_cut())]);
        for answers in [roles, identity] {
            let once = made_again(&disc, &first, &answers).unwrap();
            let twice = made_again(&disc, &once, &answers).unwrap();
            assert_eq!(twice, once);
            let count = once.evidence.sentences.iter().filter(|sentence| *sentence == made_again_sentence).count();
            assert_eq!(count, 1);
        }
    }

    #[test]
    fn a_role_list_that_leaves_a_ripped_title_out_is_an_error() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        let answers = title_roles(&[(1, TitleRole::Feature)]);
        assert_eq!(
            made_again(&disc, &first, &answers),
            Err("the owner's Assign titles does not name title 2 (t01-00002)".to_string())
        );
    }

    #[test]
    fn a_ripped_title_the_scan_lacks_is_an_error() {
        let disc = two_rival_cuts();
        let mut first = two_cuts_first_plan(&disc);
        // An earlier plan that ripped a title 9, which this scan does not have.
        let mut lost = first.titles[1].clone();
        (lost.key, lost.title) = ("t02-00009".to_string(), 9);
        first.titles.push(lost);
        let answers = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Ignored), (9, extended_cut())]);
        assert_eq!(
            made_again(&disc, &first, &answers),
            Err("title 9 (t02-00009) of the earlier plan is not in the scan".to_string())
        );
    }

    #[test]
    fn a_new_identity_makes_the_wanted_languages_anew() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        assert_eq!(first.wanted, wanted_languages(None));
        let record = tmdb_movie_json(6537, "Film", "Film", "2010-01-01", "es", Some(100));
        let tmdb = parse_movie(&record, "movie.json").unwrap();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let lookups = LookupInputs { record: Some(&tmdb), ..LookupInputs::default() };
        let answers = Overrides { identity: Some(movie_id(6537)), ..Overrides::default() };
        let mut again = inputs(&disc, lookups, &settings, &library);
        again.overrides = Some(&answers);
        again.earlier = Some(&first);
        let again = plan(&again).unwrap();
        assert_eq!(again.identity.tmdb, Some(movie_id(6537)));
        assert_eq!(again.wanted, wanted_languages(Some("es")));
    }

    #[test]
    fn an_identity_and_title_roles_together_give_both() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        let roles = title_roles(&[(1, TitleRole::Feature), (2, extended_cut())]);
        let answers = Overrides { identity: Some(movie_id(6537)), ..roles };
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!((again.identity.step, again.identity.tmdb), (IdentityStep::Reviewed, Some(movie_id(6537))));
        assert_eq!(again.identity_confidence, 1.00);
        assert_eq!(ripped_facts(&again), ripped_facts(&first));
        assert_eq!(
            again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(),
            vec![
                PlannedRole::Feature { edition: Some("Theatrical Cut".to_string()), theatrical: true },
                PlannedRole::Feature { edition: Some("Extended Cut".to_string()), theatrical: false },
            ]
        );
        assert_eq!(again.title_confidence, 1.00);
        assert_eq!(again.reviews, Vec::<ReviewReason>::new());
        let twice = made_again(&disc, &again, &answers).unwrap();
        assert_eq!(twice, again);
    }

    /// A made-up Blu-ray without Java named `label`, title `n` (from 1) lasting `minutes[n - 1].0` minutes on playlist
    /// `0000n.mpls` with the segment map `minutes[n - 1].1`.
    fn minutes_disc(label: &str, minutes: &[(u32, &str)]) -> Disc {
        let facts: Vec<(String, String, String)> = minutes
            .iter()
            .enumerate()
            .map(|(at, (length, _))| {
                let number = at + 1;
                let duration = format!("{}:{:02}:00", length / 60, length % 60);
                (duration, format!("{number:05}.mpls"), format!("{number}0000000000"))
            })
            .collect();
        let titles: Vec<Made<'_>> = facts
            .iter()
            .zip(minutes)
            .enumerate()
            .map(|(at, ((duration, playlist, size), (_, segments)))| {
                made(at as u32 + 1, duration, "8", playlist, segments, size, "", ENG)
            })
            .collect();
        made_disc(false, label, &titles)
    }

    /// The plan of `disc` with a remembered decision for `tmdb` that names no title.
    fn with_identity_only(disc: &Disc, tmdb: TmdbIdentity) -> Plan {
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = Remembered { fingerprint: "FP".to_string(), tmdb, titles: Vec::new(), by: None, keep: None };
        let mut planned_inputs = inputs(disc, LookupInputs::default(), &settings, &library);
        planned_inputs.remembered = Some(&remembered);
        run(&planned_inputs)
    }

    #[test]
    fn a_play_all_group_does_not_make_an_owners_film_tv() {
        // Groups of 44 and 44 minutes and title 3, the play-all of the two (8.3 rule 3.1's shape).
        let disc = minutes_disc("MADE_UP", &[(44, "1"), (44, "2"), (88, "1,2")]);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let before = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!((before.kind, before.kind_source), (Kind::Tv, KindSource::PlayAll));
        // Z4-34: rule 3.1 applies only to a kind from structure and the name; the owner's film stands.
        let plan = with_identity_only(&disc, movie_id(900402));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Owner));
        assert_eq!(plan.identity.tmdb, Some(movie_id(900402)));
        let identity_only = REMEMBERED_IDENTITY_ONLY.to_string();
        assert!(plan.evidence.sentences.contains(&identity_only), "{:?}", plan.evidence.sentences);
        assert!(plan.titles.iter().all(|title| matches!(title.role, PlannedRole::Feature { .. })), "{:?}", plan.titles);
        // Rule 3.5 is unchanged: the only feature is a play-all of other titles, so the plan is held for review.
        assert_eq!(plan.title_confidence, 0.60);
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
    }

    /// A made-up DVD named `label`, title `n` (from 1) lasting `minutes[n - 1]` minutes as DVD title `n`.
    fn dvd_minutes_disc(label: &str, minutes: &[u32]) -> Disc {
        let facts: Vec<(String, String, String)> = minutes
            .iter()
            .enumerate()
            .map(|(at, length)| {
                let number = at + 1;
                let duration = format!("{}:{:02}:00", length / 60, length % 60);
                (duration, format!("{number:02}"), format!("{number}000000000"))
            })
            .collect();
        let attrs: Vec<[(u32, &str); 5]> = facts
            .iter()
            .map(|(duration, number, size)| {
                [(8, "8"), (9, duration.as_str()), (11, size.as_str()), (24, number.as_str()), (26, "1-8")]
            })
            .collect();
        let streams: &[(u32, &[(u32, &str)])] = &[(0, DVD_VIDEO), (1, ENG_AC3)];
        let rows: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            (1..).zip(&attrs).map(|(number, list)| (number, list.as_slice(), streams)).collect();
        let cinfo = [DVD, &[(2, label), (32, label)]].concat();
        disc_of(&scan_text(&cinfo, &rows))
    }

    #[test]
    fn two_episodes_and_their_play_all_on_a_dvd_are_tv_by_rule_3_1() {
        let disc = dvd_minutes_disc("MADE_UP", &[45, 45, 90]);
        let plan = plan_with(&disc, LookupInputs::default());
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::PlayAll));
        let roles: Vec<(u32, PlannedRole)> =
            plan.titles.iter().map(|planned| (planned.title, planned.role.clone())).collect();
        let numbered = |title: u32, numbers: &[u32]| (title, episode(None, numbers, None));
        assert_eq!(roles, [numbered(1, &[1]), numbered(2, &[2]), numbered(3, &[])]);
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped]);
    }

    #[test]
    fn a_dvds_play_all_longer_than_an_episode_can_be_is_not_ripped() {
        // 140 minutes is no episode (8.2), so the TV plan of a disc no database knows does not hold it (PU-16).
        let disc = dvd_minutes_disc("MADE_UP", &[70, 70, 140]);
        let plan = plan_with(&disc, LookupInputs::default());
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::PlayAll));
        let roles: Vec<(u32, PlannedRole)> =
            plan.titles.iter().map(|planned| (planned.title, planned.role.clone())).collect();
        assert_eq!(roles, [(1, episode(None, &[1], None)), (2, episode(None, &[2], None))]);
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped]);
    }

    #[test]
    fn a_dvd_a_database_calls_a_film_stays_a_film() {
        // PU-16: a kind from TheDiscDB or the owner stands above the rule, as on a Blu-ray.
        let disc = dvd_minutes_disc("MADE_UP", &[45, 45, 90]);
        let record: DiscDbRecord = serde_json::from_value(json!({
            "media": {"title": "Film", "year": 2010, "type": "Movie", "external_ids": {"tmdb": "77"}},
            "titles": []
        }))
        .unwrap();
        let lookups = LookupInputs { discdb_by_fingerprint: Some(&record), ..LookupInputs::default() };
        let known = plan_with(&disc, lookups);
        let owned = with_identity_only(&disc, movie_id(900402));
        for (plan, source, whose) in [
            (known, KindSource::Discdb, "TheDiscDB states the disc is a movie (8.2)"),
            (owned, KindSource::Owner, "the owner's identity is a film (phase 4 design, part 10)"),
        ] {
            assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, source));
            assert_eq!(plan.titles.iter().map(|planned| planned.title).collect::<Vec<_>>(), [3]);
            assert_eq!(plan.evidence.title_rule, Some(TitleRule::Structure));
            let without_3_1 = format!("8.3 rule 3.1: group 03:1-8 is play-all shaped, but {whose}");
            assert!(
                plan.evidence.sentences.iter().any(|sentence| sentence.starts_with(&without_3_1)),
                "{:?}",
                plan.evidence.sentences
            );
        }
    }

    #[test]
    fn a_film_dvd_only_tmdb_knows_whose_extras_make_a_play_all_is_held() {
        let disc = dvd_minutes_disc("MADE_UP_FILM", &[90, 30, 30, 30]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(90)));
        let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert!(plan.evidence.sentences.contains(&HELD_BY_TMDB_MATCH.to_string()), "{:?}", plan.evidence.sentences);
        assert_eq!(plan.titles.first().map(|planned| planned.title), Some(1));
    }

    #[test]
    fn a_dvds_play_alls_do_not_count_against_a_shows_running_times() {
        // Two episodes of 22 minutes and their play-all twice: with the play-alls the middle length would be 33.
        let disc = dvd_minutes_disc("SHOW", &[22, 22, 44, 44]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (show_search(), show_of(&[Some(22), Some(22)]));
        let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::TmdbMatch));
    }

    #[test]
    fn a_remembered_show_with_no_title_gives_an_unmapped_tv_plan() {
        // A 125-minute title (longer than an episode, 8.2) and three of 44 minutes.
        let disc = minutes_disc("MADE_UP", &[(125, "1"), (44, "2"), (44, "3"), (44, "4")]);
        let plan = with_identity_only(&disc, show_id(900401));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Owner));
        assert_eq!(plan.identity.tmdb, Some(show_id(900401)));
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::Remembered, 1.00));
        assert_eq!(plan.titles.iter().map(|title| title.title).collect::<Vec<_>>(), vec![2, 3, 4]);
        assert!(plan.titles.iter().all(|title| title.suggested && !title.remembered), "{:?}", plan.titles);
        assert!(plan.reviews.contains(&ReviewReason::TvUnmapped), "{:?}", plan.reviews);
        let identity_only = REMEMBERED_IDENTITY_ONLY.to_string();
        assert!(plan.evidence.sentences.contains(&identity_only), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn a_remembered_film_with_no_title_plans_a_film() {
        // Three near-equal feature-length groups: TV by structure (8.2) without the owner.
        let disc = minutes_disc("MADE_UP", &[(100, "1"), (101, "2"), (102, "3")]);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let before = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!((before.kind, before.kind_source), (Kind::Tv, KindSource::Structure));
        let plan = with_identity_only(&disc, movie_id(900402));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Owner));
        assert!(!plan.titles.is_empty());
        assert!(plan.titles.iter().all(|title| matches!(title.role, PlannedRole::Feature { .. })), "{:?}", plan.titles);
    }

    #[test]
    fn the_owners_set_identity_gives_the_kind_of_a_fresh_plan() {
        let disc = minutes_disc("MADE_UP", &[(100, "1"), (101, "2"), (102, "3")]);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let answers = Overrides { identity: Some(movie_id(900402)), ..Overrides::default() };
        let mut planned_inputs = inputs(&disc, LookupInputs::default(), &settings, &library);
        planned_inputs.overrides = Some(&answers);
        let plan = run(&planned_inputs);
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Owner));
        assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::Reviewed, Some(movie_id(900402))));
    }

    #[test]
    fn a_plan_made_again_with_episode_roles_is_tv() {
        let disc = two_rival_cuts();
        let first = two_cuts_first_plan(&disc);
        assert_eq!(first.kind, Kind::Movie);
        let roles = title_roles(&[
            (1, TitleRole::Episodes { season: 3, episodes: vec![1] }),
            (2, TitleRole::Episodes { season: 3, episodes: vec![2] }),
        ]);
        let answers = Overrides { identity: Some(show_id(900401)), ..roles };
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!((again.kind, again.kind_source), (Kind::Tv, KindSource::Owner));
        assert_eq!(again.mode, first.mode);
        assert_eq!(ripped_facts(&again), ripped_facts(&first));
        assert_eq!(
            again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(),
            vec![episode(Some(3), &[1], None), episode(Some(3), &[2], None)]
        );
        assert!(again.titles.iter().all(|title| !title.suggested && title.remembered), "{:?}", again.titles);
        let twice = made_again(&disc, &again, &answers).unwrap();
        assert_eq!(twice, again);
    }

    /// The first plan of an unmapped TV scan with no season (`episodes_disc` named "SHOW_D2"): TV by structure.
    fn unmapped_first_plan(disc: &Disc) -> Plan {
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(disc, LookupInputs::default(), &settings, &library));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Structure));
        plan
    }

    #[test]
    fn a_plan_made_again_with_film_roles_is_a_film() {
        let disc = episodes_disc("SHOW_D2", false);
        let first = unmapped_first_plan(&disc);
        let answers = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Ignored), (3, TitleRole::Ignored)]);
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!((again.kind, again.kind_source), (Kind::Movie, KindSource::Owner));
        assert_eq!(again.mode, first.mode);
        assert_eq!(
            again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(),
            vec![feature(None), PlannedRole::NotWanted, PlannedRole::NotWanted]
        );
    }

    #[test]
    fn a_plan_made_again_with_only_a_season_fills_the_titles_that_have_none() {
        let disc = episodes_disc("SHOW_D2", false);
        let first = unmapped_first_plan(&disc);
        let no_season =
            |title: &PlannedTitle| matches!(&title.role, PlannedRole::Episode(found) if found.season.is_none());
        assert!(first.titles.iter().all(no_season));
        let answers = Overrides { season: Some(2), ..Overrides::default() };
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!((again.kind, again.kind_source), (Kind::Tv, KindSource::Structure));
        assert_eq!(
            again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(),
            vec![episode(Some(2), &[1], None), episode(Some(2), &[2], None), episode(Some(2), &[3], None)]
        );
        // Still suggestions: only the season was answered.
        assert!(again.titles.iter().all(|title| title.suggested), "{:?}", again.titles);
        assert_eq!(ripped_facts(&again), ripped_facts(&first));
    }

    #[test]
    fn a_plan_made_again_with_only_not_wanted_keeps_its_kind() {
        let disc = episodes_disc("SHOW_D2", false);
        let first = unmapped_first_plan(&disc);
        let answers = title_roles(&[(1, TitleRole::Ignored), (2, TitleRole::Ignored), (3, TitleRole::Ignored)]);
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!((again.kind, again.kind_source), (Kind::Tv, KindSource::Structure));
        assert!(again.titles.iter().all(|title| title.role == PlannedRole::NotWanted), "{:?}", again.titles);
        // With an identity as well, the identity's kind decides.
        let answers = Overrides { identity: Some(movie_id(900402)), ..answers };
        let again = made_again(&disc, &first, &answers).unwrap();
        assert_eq!((again.kind, again.kind_source), (Kind::Movie, KindSource::Owner));
    }

    /// The first plan of `episodes_disc` as a database gave it: season 1, episodes 1, 2-3 and 4, each with a name,
    /// none a suggestion.
    fn named_episodes_plan(disc: &Disc) -> Plan {
        let mut earlier = unmapped_first_plan(disc);
        let given = [(&[1][..], "First"), (&[2, 3][..], "Second and Third"), (&[4][..], "Fourth")];
        for (title, (numbers, name)) in earlier.titles.iter_mut().zip(given) {
            title.role = episode(Some(1), numbers, Some(name));
            title.suggested = false;
        }
        earlier
    }

    /// Episode answers of season 1 for titles 1, 2 and 3, title 3 as `third`: what the sheet sends, every title named
    /// as it stands but title 3.
    fn as_it_stands(third: &[u32]) -> Overrides {
        title_roles(&[
            (1, TitleRole::Episodes { season: 1, episodes: vec![1] }),
            (2, TitleRole::Episodes { season: 1, episodes: vec![2, 3] }),
            (3, TitleRole::Episodes { season: 1, episodes: third.to_vec() }),
        ])
    }

    #[test]
    fn a_title_a_database_gave_named_as_it_stands_keeps_its_name() {
        let disc = episodes_disc("SHOW_D2", false);
        let earlier = named_episodes_plan(&disc);
        let again = made_again(&disc, &earlier, &as_it_stands(&[4])).unwrap();
        assert_eq!(
            again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(),
            vec![
                episode(Some(1), &[1], Some("First")),
                episode(Some(1), &[2, 3], Some("Second and Third")),
                episode(Some(1), &[4], Some("Fourth")),
            ]
        );
        assert!(again.titles.iter().all(|title| !title.suggested && title.remembered), "{:?}", again.titles);
    }

    #[test]
    fn a_title_a_database_gave_with_no_season_keeps_its_name_and_takes_the_owners_season() {
        let disc = episodes_disc("SHOW_D2", false);
        let mut earlier = named_episodes_plan(&disc);
        for title in &mut earlier.titles {
            if let PlannedRole::Episode(episode) = &mut title.role {
                episode.season = None;
            }
        }
        let again = made_again(&disc, &earlier, &as_it_stands(&[4])).unwrap();
        assert_eq!(
            again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(),
            vec![
                episode(Some(1), &[1], Some("First")),
                episode(Some(1), &[2, 3], Some("Second and Third")),
                episode(Some(1), &[4], Some("Fourth")),
            ]
        );
        let twice = made_again(&disc, &again, &as_it_stands(&[4])).unwrap();
        assert_eq!(twice, again);
    }

    #[test]
    fn a_title_a_database_gave_given_other_numbers_takes_the_fresh_role() {
        let disc = episodes_disc("SHOW_D2", false);
        let earlier = named_episodes_plan(&disc);
        let again = made_again(&disc, &earlier, &as_it_stands(&[5])).unwrap();
        assert_eq!(again.titles[2].role, episode(Some(1), &[5], None));
        assert_eq!(again.titles[1].role, episode(Some(1), &[2, 3], Some("Second and Third")));
    }

    #[test]
    fn a_suggestion_confirmed_as_suggested_takes_the_fresh_role() {
        let disc = episodes_disc("SHOW_D2", false);
        let mut earlier = named_episodes_plan(&disc);
        earlier.titles[1].suggested = true;
        let again = made_again(&disc, &earlier, &as_it_stands(&[4])).unwrap();
        // T43-E20: an answered two-episode title files with no name.
        assert_eq!(again.titles[1].role, episode(Some(1), &[2, 3], None));
        assert!(!again.titles[1].suggested && again.titles[1].remembered, "{:?}", again.titles[1]);
    }

    #[test]
    fn a_plan_that_kept_its_names_made_again_from_itself_is_the_same_plan() {
        let disc = episodes_disc("SHOW_D2", false);
        let earlier = named_episodes_plan(&disc);
        for third in [&[4][..], &[5][..]] {
            let answers = as_it_stands(third);
            let once = made_again(&disc, &earlier, &answers).unwrap();
            let twice = made_again(&disc, &once, &answers).unwrap();
            assert_eq!(twice, once);
        }
    }

    /// `named_episodes_plan` identified as the show 900401, which gave the names.
    fn named_show_plan(disc: &Disc) -> Plan {
        let mut earlier = named_episodes_plan(disc);
        earlier.identity.tmdb = Some(show_id(900401));
        earlier
    }

    /// The episode roles of season 1 a named plan leaves its titles under another show: its numbers and no name.
    fn unnamed_episodes() -> Vec<PlannedRole> {
        vec![episode(Some(1), &[1], None), episode(Some(1), &[2, 3], None), episode(Some(1), &[4], None)]
    }

    #[test]
    fn titles_named_as_they_stand_under_another_show_keep_no_name() {
        let disc = episodes_disc("SHOW_D2", false);
        let earlier = named_show_plan(&disc);
        let answers = Overrides { identity: Some(show_id(900402)), ..as_it_stands(&[4]) };
        let again = made_again(&disc, &earlier, &answers).unwrap();
        assert_eq!(again.identity.tmdb, Some(show_id(900402)));
        assert_eq!(again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(), unnamed_episodes());
        let twice = made_again(&disc, &again, &answers).unwrap();
        assert_eq!(twice, again);
    }

    /// The first plan of a disc TheDiscDB maps to the show 87108 with a name for every episode, made while `tmdb` is
    /// remembered for the disc with no title (a job discarded with its show remembered).
    fn mapped_with_identity_only(tmdb: TmdbIdentity) -> Plan {
        let log = pinned_log(CHERNOBYL_1, CHERNOBYL_1_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let remembered = Remembered {
            fingerprint: log.fingerprint.clone(),
            tmdb,
            titles: Vec::new(),
            by: None,
            keep: None,
        };
        let mut planned_inputs = inputs(&log.disc, log.lookups(), &settings, &library);
        planned_inputs.fingerprint = Some(log.fingerprint.as_str());
        planned_inputs.remembered = Some(&remembered);
        run(&planned_inputs)
    }

    #[test]
    fn a_mapped_disc_first_planned_under_another_remembered_show_takes_the_numbers_and_no_name() {
        let plan = mapped_with_identity_only(show_id(900402));
        assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::Remembered, Some(show_id(900402))));
        assert_eq!(
            plan.titles,
            vec![
                planned("t00-00801", 1, episode(Some(1), &[1], None), 3534, 28_652_482_560, Some("00801.mpls")),
                planned("t01-00802", 8, episode(Some(1), &[2], None), 3896, 31_796_779_008, Some("00802.mpls")),
                planned("t02-00803", 7, episode(Some(1), &[3], None), 3707, 30_230_642_688, Some("00803.mpls")),
            ]
        );
    }

    #[test]
    fn a_mapped_disc_first_planned_under_its_own_remembered_show_keeps_every_name() {
        let plan = mapped_with_identity_only(show_id(87108));
        assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::Remembered, Some(show_id(87108))));
        assert_eq!(plan.titles, pinned_log(CHERNOBYL_1, CHERNOBYL_1_API).plan().titles);
        let named = |title: &PlannedTitle| matches!(&title.role, PlannedRole::Episode(found) if found.name.is_some());
        assert!(plan.titles.iter().all(named), "{:?}", plan.titles);
    }

    #[test]
    fn the_map_keeps_its_names_only_for_the_show_thediscdb_names() {
        // The record the map is read from is the fingerprint's. `of_map` and `of_disc_id` are the TMDb IDs of the two
        // records, and `given` the show the owner gives, remembered or in review.
        let log = pinned_log(CHERNOBYL_1, CHERNOBYL_1_API);
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let with_id = |id: Option<&str>| {
            let mut record = log.record.clone();
            record.media.as_mut().expect("the answer has media").external_ids.tmdb = id.map(str::to_string);
            record
        };
        let named = |of_map: Option<&str>, of_disc_id: Option<Option<&str>>, given: i64, reviewed: bool| -> bool {
            let (map, by_disc_id) = (with_id(of_map), of_disc_id.map(with_id));
            let lookups = LookupInputs {
                discdb_by_fingerprint: Some(&map),
                discdb_by_disc_id: by_disc_id.as_ref(),
                ..log.name_only()
            };
            let remembered =
                Remembered {
                    fingerprint: log.fingerprint.clone(),
                    tmdb: show_id(given),
                    titles: Vec::new(),
                    by: None,
                    keep: None,
                };
            let answers = Overrides { identity: Some(show_id(given)), ..Overrides::default() };
            let mut planned_inputs = inputs(&log.disc, lookups, &settings, &library);
            match reviewed {
                true => planned_inputs.overrides = Some(&answers),
                false => planned_inputs.remembered = Some(&remembered),
            }
            let plan = run(&planned_inputs);
            assert_eq!(plan.identity.tmdb, Some(show_id(given)));
            let names: Vec<bool> = plan
                .titles
                .iter()
                .map(|title| matches!(&title.role, PlannedRole::Episode(episode) if episode.name.is_some()))
                .collect();
            assert!(names == [true; 3] || names == [false; 3], "{:?}", plan.titles);
            names[0]
        };
        for reviewed in [false, true] {
            assert!(named(Some("87108"), None, 87108, reviewed));
            assert!(!named(Some("87108"), None, 900402, reviewed));
            // The disc ID's record names the show the fingerprint's leaves out: both describe the one disc.
            assert!(named(None, Some(Some("87108")), 87108, reviewed));
            assert!(!named(None, Some(Some("87108")), 900402, reviewed));
            // The two records name two shows: the map, and so its names, are the fingerprint's record's.
            assert!(named(Some("87108"), Some(Some("900402")), 87108, reviewed));
            assert!(!named(Some("87108"), Some(Some("900402")), 900402, reviewed));
            // TheDiscDB names no show, so nothing says the names are the given show's.
            assert!(!named(None, None, 87108, reviewed));
        }
    }

    #[test]
    fn titles_named_as_they_stand_under_the_same_show_keep_every_name() {
        let disc = episodes_disc("SHOW_D2", false);
        let earlier = named_show_plan(&disc);
        let answers = Overrides { identity: Some(show_id(900401)), ..as_it_stands(&[4]) };
        let again = made_again(&disc, &earlier, &answers).unwrap();
        assert_eq!(
            again.titles.iter().map(|title| &title.role).collect::<Vec<_>>(),
            earlier.titles.iter().map(|title| &title.role).collect::<Vec<_>>()
        );
    }

    #[test]
    fn another_show_answered_alone_keeps_the_numbers_and_no_name() {
        let disc = episodes_disc("SHOW_D2", false);
        let earlier = named_show_plan(&disc);
        let answers = Overrides { identity: Some(show_id(900402)), ..Overrides::default() };
        let again = made_again(&disc, &earlier, &answers).unwrap();
        assert_eq!(again.titles.iter().map(|title| title.role.clone()).collect::<Vec<_>>(), unnamed_episodes());
        assert_eq!(ripped_facts(&again), ripped_facts(&earlier));
        let twice = made_again(&disc, &again, &answers).unwrap();
        assert_eq!(twice, again);
    }

    #[test]
    fn the_same_show_answered_alone_keeps_every_name() {
        let disc = episodes_disc("SHOW_D2", false);
        let earlier = named_show_plan(&disc);
        let answers = Overrides { identity: Some(show_id(900401)), ..Overrides::default() };
        let again = made_again(&disc, &earlier, &answers).unwrap();
        assert_eq!(again.titles, earlier.titles);
    }

    #[test]
    fn the_space_margins_are_spec_7s() {
        assert_eq!((DIRECT_SPACE_MARGIN, COPY_SPACE_MARGIN, WRITE_SPACE_MARGIN), (0.05, 0.02, 0.05));
    }

    #[test]
    fn a_direct_rip_needs_the_planned_titles_sizes_plus_5_percent() {
        let one = pinned_log(JOHN_WICK_UHD, JOHN_WICK_UHD_API).plan();
        assert_eq!(one.mode, Mode::Direct);
        // 67,757,930,496 bytes times 1.05 is 71,145,827,020.8: rounded up. The disc size does not count in Direct mode.
        assert_eq!(staging_bytes_needed(&one, 0), 71_145_827_021);
        assert_eq!(staging_bytes_needed(&one, 99_999_999_999), 71_145_827_021);
        // Three episodes: 90,679,904,256 bytes times 1.05.
        let three = pinned_log(CHERNOBYL_1, CHERNOBYL_1_API).plan();
        assert_eq!(staging_bytes_needed(&three, 0), 95_213_899_469);
    }

    #[test]
    fn a_planned_title_without_a_size_counts_nothing() {
        let disc = one_feature("");
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let plan = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!((plan.mode, plan.titles.len(), plan.titles[0].size), (Mode::Direct, 1, None));
        assert_eq!(staging_bytes_needed(&plan, 50_000_000_000), 0);
    }

    #[test]
    fn a_whole_disc_copy_needs_the_disc_size_plus_2_percent() {
        let disc = two_rivals();
        // With no direct rip below the threshold (design part 8.1), so that the plan is in copy mode.
        let settings = Settings { direct_candidates_max: 0, ..Settings::default() };
        let library = LibraryFacts::default();
        let plan = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!(plan.mode, Mode::Copy);
        // The 56.9 GB UHD of EXP-03: 56,900,000,000 bytes times 1.02; the planned titles do not count in copy mode.
        assert_eq!(staging_bytes_needed(&plan, 56_900_000_000), 58_038_000_000);
        assert_eq!(staging_bytes_needed(&plan, 101), 104);
        assert_eq!(staging_bytes_needed(&plan, 0), 0);
    }

    /// One rival group of three 100-minute titles on segment map 1, without Java, each with chapters and its own audio
    /// (English, Spanish, French): rule 3.4 picks none of them, so the first is the feature and the other two are still
    /// in the running (three candidates).
    fn three_rivals_without_a_pick() -> Disc {
        const FRA: &[&[(u32, &str)]] = &[FRA_AC3];
        made_disc(
            false,
            "THREE_RIVALS",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "1", "31000000000", "", SPA),
                made(3, "1:40:00", "16", "00003.mpls", "1", "32000000000", "", FRA),
            ],
        )
    }

    /// Five rival groups of 130 minutes whose segments share nothing: five features, a film in copy mode by default.
    fn five_cuts() -> Disc {
        let playlists: Vec<String> = (1..=5).map(|number| format!("{number:05}.mpls")).collect();
        let segments: Vec<String> = (1..=5).map(|number| number.to_string()).collect();
        let titles: Vec<Made<'_>> = (0..5)
            .map(|index| {
                made(index as u32 + 1, "2:10:00", "20", &playlists[index], &segments[index], "40000000000", "", ENG)
            })
            .collect();
        made_disc(false, "FIVE_CUTS", &titles)
    }

    #[test]
    fn a_copy_plan_lists_its_whole_candidate_set() {
        let disc = three_rivals_without_a_pick();
        let library = LibraryFacts::default();
        let two = Settings { direct_candidates_max: 2, ..Settings::default() };
        let four = Settings { direct_candidates_max: 4, ..Settings::default() };
        let copy = run(&inputs(&disc, LookupInputs::default(), &two, &library));
        let direct = run(&inputs(&disc, LookupInputs::default(), &four, &library));
        assert_eq!((copy.title_confidence, copy.mode), (0.60, Mode::Copy));
        assert_eq!((direct.title_confidence, direct.mode), (0.60, Mode::Direct));
        let expected = vec![
            planned("t00-00001", 1, feature(None), 6000, 30_000_000_000, Some("00001.mpls")),
            planned("t01-00002", 2, feature(None), 6000, 31_000_000_000, Some("00002.mpls")),
            planned("t02-00003", 3, feature(None), 6000, 32_000_000_000, Some("00003.mpls")),
        ];
        assert_eq!(copy.titles, expected);
        assert_eq!(direct.titles, expected);
        assert_eq!(
            copy.evidence.sentences.last().map(String::as_str),
            Some("title confidence 0.60, 3 candidate titles (limit 2): whole-disc copy mode (6.3)")
        );
    }

    #[test]
    fn a_copy_plan_whose_candidates_are_all_picks_lists_each_once() {
        let library = LibraryFacts::default();
        let disc = five_cuts();
        let plan = run(&inputs(&disc, LookupInputs::default(), &Settings::default(), &library));
        assert_eq!(plan.mode, Mode::Copy);
        assert_eq!(plan.titles.iter().map(|title| title.title).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
        let keys: Vec<&str> = plan.titles.iter().map(|title| title.key.as_str()).collect();
        assert_eq!(keys, vec!["t00-00001", "t01-00002", "t02-00003", "t03-00004", "t04-00005"]);

        let none = Settings { direct_candidates_max: 0, ..Settings::default() };
        let disc = two_rival_cuts();
        let plan = run(&inputs(&disc, LookupInputs::default(), &none, &library));
        assert_eq!(plan.mode, Mode::Copy);
        assert_eq!(plan.titles.iter().map(|title| title.title).collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn the_fallback_keeps_the_first_titles_and_their_keys() {
        let disc = five_cuts();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let copy = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!((copy.mode, copy.titles.len()), (Mode::Copy, 5));
        let fallen = fallen_back(&copy, 2).expect("the plan has titles");
        assert_eq!(fallen.mode, Mode::Direct);
        assert_eq!(fallen.titles, copy.titles[..2].to_vec());
        let keys: Vec<&str> = fallen.titles.iter().map(|title| title.key.as_str()).collect();
        assert_eq!(keys, vec!["t00-00001", "t01-00002"]);
        assert_eq!((&fallen.identity, &fallen.reviews), (&copy.identity, &copy.reviews));
        // Nothing else changes.
        assert_eq!(fallen, Plan { mode: Mode::Direct, titles: copy.titles[..2].to_vec(), ..copy.clone() });
        // A limit above the plan's titles keeps them all.
        assert_eq!(fallen_back(&copy, 9).map(|plan| plan.titles), Some(copy.titles.clone()));
    }

    #[test]
    fn there_is_nothing_to_fall_back_to_without_titles_or_with_a_limit_of_0() {
        let disc = five_cuts();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let copy = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!(fallen_back(&copy, 0), None);
        let empty = Plan { titles: Vec::new(), ..copy };
        assert_eq!(fallen_back(&empty, 2), None);
        assert_eq!(fallen_back(&empty, 0), None);
    }

    /// Three 100-second titles numbered 0, 3 and 7: none passes the candidate filter, so the plan has no title.
    fn short_titles() -> Disc {
        made_disc(
            false,
            "SHORT_TITLES",
            &[
                made(0, "0:01:40", "0", "00010.mpls", "1", "100000000", "", ENG),
                made(3, "0:01:40", "0", "00013.mpls", "2", "110000000", "", ENG),
                made(7, "0:01:40", "0", "00017.mpls", "3", "120000000", "", ENG),
            ],
        )
    }

    #[test]
    fn a_plan_with_no_title_offers_every_given_title_as_not_wanted() {
        let disc = short_titles();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let empty = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!((empty.mode, empty.titles.len()), (Mode::Copy, 0));
        let offered = offering(&empty, &disc, &[3, 0, 7], false);
        assert_eq!(
            offered.titles,
            vec![
                planned("t00-00013", 3, PlannedRole::NotWanted, 100, 110_000_000, Some("00013.mpls")),
                planned("t01-00010", 0, PlannedRole::NotWanted, 100, 100_000_000, Some("00010.mpls")),
                planned("t02-00017", 7, PlannedRole::NotWanted, 100, 120_000_000, Some("00017.mpls")),
            ]
        );
        // Only the titles are added.
        assert_eq!(offered, Plan { titles: offered.titles.clone(), ..empty.clone() });

        // A plan with titles comes back as it is.
        let disc = five_cuts();
        let copy = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        assert_eq!(offering(&copy, &disc, &[3, 0, 7], false), copy);
    }

    #[test]
    fn a_plan_made_again_from_an_offered_plan_keeps_every_key() {
        let disc = short_titles();
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let empty = run(&inputs(&disc, LookupInputs::default(), &settings, &library));
        let offered = offering(&empty, &disc, &[3, 0, 7], false);
        let answers = title_roles(&[(0, TitleRole::Ignored), (3, TitleRole::Feature), (7, TitleRole::Ignored)]);
        let again = made_again(&disc, &offered, &answers).unwrap();
        let keys: Vec<&str> = again.titles.iter().map(|title| title.key.as_str()).collect();
        assert_eq!(keys, vec!["t00-00013", "t01-00010", "t02-00017"]);
        assert_eq!(ripped_facts(&again), ripped_facts(&offered));
        let roles: Vec<PlannedRole> = again.titles.iter().map(|title| title.role.clone()).collect();
        let the_feature = PlannedRole::Feature { edition: None, theatrical: true };
        assert_eq!(roles, vec![the_feature, PlannedRole::NotWanted, PlannedRole::NotWanted]);
        assert_eq!((again.mode, again.title_confidence), (Mode::Copy, 1.00));
        assert_eq!(again.wanted_titles().map(|title| title.title).collect::<Vec<_>>(), vec![3]);
    }

    // Phase 4 design part 10, source 3 (T44-R9 to R14): one fitting TMDb match gives the disc's kind.

    /// A disc of titles of these minutes (`minutes_disc`), title n on segment n.
    fn plain_disc(label: &str, minutes: &[u32]) -> Disc {
        let segments: Vec<String> = (1..=minutes.len()).map(|number| number.to_string()).collect();
        let titles: Vec<(u32, &str)> =
            minutes.iter().zip(&segments).map(|(minutes, at)| (*minutes, at.as_str())).collect();
        minutes_disc(label, &titles)
    }

    /// TMDb's search for MADE_UP_FILM: one film, 501, "Made Up Film".
    fn made_up_film_search() -> TmdbSearch {
        let text = search_json(&[("movie", 501, "Made Up Film", "Made Up Film", "2015-01-01")]);
        parse_search(&text, "search.json").unwrap()
    }

    /// TMDb's record of film 501 with this running time in minutes.
    fn made_up_film(runtime: Option<u32>) -> TmdbRecord {
        let text = tmdb_movie_json(501, "Made Up Film", "Made Up Film", "2015-01-01", "en", runtime);
        parse_movie(&text, "movie.json").unwrap()
    }

    /// The plan of `disc` with these lookups and the default settings.
    fn plan_with(disc: &Disc, lookups: LookupInputs<'_>) -> Plan {
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        run(&inputs(disc, lookups, &settings, &library))
    }

    /// The kind's sentence of a plan whose kind the match gave.
    fn matched(kind: &str) -> String {
        format!("the disc is {kind}: one TMDb match fits (phase 4 design, part 10)")
    }

    #[test]
    fn three_alike_feature_length_titles_and_one_fitting_film_plan_a_held_film() {
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 102]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(101)));
        let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert_eq!(plan.titles.iter().map(|title| title.title).collect::<Vec<_>>(), vec![1, 2, 3]);
        assert!(plan.evidence.sentences.contains(&matched("a movie")));
        assert!(plan.evidence.sentences.contains(&HELD_BY_TMDB_MATCH.to_string()));
        assert!(!plan.evidence.kind_lookup_pending);
        assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::TmdbOne, Some(movie_id(501))));
    }

    #[test]
    fn the_designs_100_101_and_115_minutes_with_a_film_of_115_are_held() {
        // Phase 4 design part 10 (Z4-34): TV by structure; as a film rule 3 finds one rival and would file it.
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 115]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(115)));
        let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        assert_eq!(plan.titles.first().map(|title| title.title), Some(3));
        assert!(plan.evidence.sentences.contains(&HELD_BY_TMDB_MATCH.to_string()));
    }

    #[test]
    fn a_film_the_match_only_names_changes_in_its_source_one_sentence_and_the_one_key() {
        // T44-R9, T44-E2: one title of 119 minutes is a film by structure too; the match names itself as the source,
        // and nothing but the kind's sentence and `kind_match_fit` changes. The plan told the match gave nothing
        // (record `No`) is the plan as before.
        let disc = plain_disc("MADE_UP_FILM", &[119]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(119)));
        let open = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        let before = plan_with(
            &disc,
            LookupInputs {
                kind_match_record: Some(KindMatchRecord::No),
                ..searched(name.as_ref(), &search, Some(&record))
            },
        );
        assert_eq!((open.kind, open.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!((before.kind, before.kind_source), (Kind::Movie, KindSource::Default));
        assert_eq!((open.title_confidence, open.mode), (0.85, Mode::Direct));
        assert_eq!((open.evidence.kind_match_fit, open.evidence.kind_lookup_pending), (true, false));
        assert_eq!((before.evidence.kind_match_fit, before.evidence.kind_lookup_pending), (false, false));
        let mut as_before = open.clone();
        as_before.kind_source = KindSource::Default;
        as_before.evidence.kind_match_fit = false;
        for sentence in &mut as_before.evidence.sentences {
            if *sentence == matched("a movie") {
                *sentence = "the disc is a movie: no TV evidence".to_string();
            }
        }
        assert_eq!(as_before, before);
    }

    #[test]
    fn a_fitting_film_over_a_play_all_of_two_episodes_runs_rule_3_without_3_1_and_is_held() {
        // Two episode-length titles of 50 and 55 minutes and their play-all of 105: structure alone does not say TV,
        // rule 3.1 would. The film of 105 minutes stands (Z4-34), rule 3 runs without 3.1 and the plan is held.
        let disc = minutes_disc("MADE_UP_FILM", &[(50, "1"), (55, "2"), (105, "1,2")]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(105)));
        let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!(plan.titles.first().map(|title| title.title), Some(3));
        assert_eq!(plan.title_confidence, 0.60);
        assert!(plan.reviews.contains(&ReviewReason::TitleAmbiguous), "{:?}", plan.reviews);
        let without_3_1 = "8.3 rule 3.1: group 1,2 is play-all shaped, but the TMDb match is a film (phase 4 design, \
                           part 10), so rule 3 runs without 3.1";
        assert!(plan.evidence.sentences.contains(&without_3_1.to_string()), "{:?}", plan.evidence.sentences);
        assert!(plan.evidence.sentences.contains(&HELD_BY_TMDB_MATCH.to_string()));
        // Told the match gave nothing, rule 3.1 makes the disc TV as before.
        let closed = plan_with(
            &disc,
            LookupInputs {
                kind_match_record: Some(KindMatchRecord::No),
                ..searched(name.as_ref(), &search, Some(&record))
            },
        );
        assert_eq!((closed.kind, closed.kind_source), (Kind::Tv, KindSource::PlayAll));
    }

    /// TMDb's search for SHOW (show 99) and its record with season 1's episodes of these minutes.
    fn show_of(runtimes: &[Option<u32>]) -> TmdbRecord {
        let names = ["One", "Two", "Three", "Four"];
        let episodes: Vec<(u32, &str, Option<u32>)> =
            runtimes.iter().enumerate().map(|(at, runtime)| (at as u32 + 1, names[at], *runtime)).collect();
        parse_tv(&tmdb_tv_json(99, "Show", "2010-01-01", "en", &[(1, &episodes)]), "tv.json").unwrap()
    }

    #[test]
    fn a_search_identity_of_the_other_kind_than_the_planned_disc_is_held() {
        // T44-R14: one 100-minute title named SHOW, without Java: structure says movie, but TMDb's one plausible
        // result is a show whose episodes last 100 minutes, and it fits the 100-minute group. The match gives the
        // kind: spec 8.5's unmapped TV plan, held with tv_unmapped.
        let disc = made_disc(false, "SHOW", &[made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG)]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = show_search();
        let record = show_of(&[Some(100), Some(100)]);
        let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::TmdbMatch));
        assert_eq!((plan.identity.step, plan.identity_confidence), (IdentityStep::TmdbOne, 0.90));
        assert_eq!((plan.identity.tmdb, plan.identity.review), (Some(show_id(99)), None));
        assert_eq!(plan.titles.iter().map(|title| title.title).collect::<Vec<_>>(), vec![1]);
        assert!(matches!(plan.titles[0].role, PlannedRole::Episode(_)), "{:?}", plan.titles[0].role);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert_eq!(plan.reviews, vec![ReviewReason::TvUnmapped]);
        assert!(plan.evidence.sentences.contains(&matched("TV")));
        assert!(!plan.evidence.sentences.contains(&HELD_BY_TMDB_MATCH.to_string()));
        assert_eq!(plan.session, None);
    }

    #[test]
    fn firefly_disc_1_without_thediscdb_and_a_tv_search_identity_is_held() {
        // Firefly disc 1 (DVD) with TheDiscDB answering no record: the double-length pilot defeats 8.2's 15% spread,
        // there is no season marker and no title is a play-all by length (PU-16), so structure says movie. TMDb's one
        // plausible result is the show, whose episodes last about 43 minutes and fit the disc's episode-length groups:
        // the match makes the disc TV (T44-R14), an unmapped plan held with tv_unmapped whose episode-length titles are
        // ripped.
        let log = pinned_log(FIREFLY_1, FIREFLY_1_API);
        let text = search_json(&[("tv", 1437, "Firefly", "Firefly", "2002-09-20")]);
        let search = parse_search(&text, "search.json").unwrap();
        let episodes: &[(u32, &str, Option<u32>)] =
            &[(1, "One", Some(86)), (2, "Two", Some(43)), (3, "Three", Some(43)), (4, "Four", Some(43))];
        let record = parse_tv(&tmdb_tv_json(1437, "Firefly", "2002-09-20", "en", &[(1, episodes)]), "tv.json").unwrap();
        let plan = plan_with(&log.disc, searched(log.name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::TmdbMatch));
        assert_eq!(plan.identity.step, IdentityStep::TmdbOne);
        assert_eq!(plan.identity.tmdb, Some(show_id(1437)));
        assert_eq!(plan.reviews, vec![ReviewReason::TvUnmapped]);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        assert!(plan.titles.iter().all(|title| matches!(title.role, PlannedRole::Episode(_))), "{:?}", plan.titles);
        assert!(plan.titles.len() > 1, "{:?}", plan.titles);
    }

    #[test]
    fn the_match_is_closed_where_its_rule_does_not_hold() {
        // T44-R10 and R11: each case plans as before, from structure, without the mark.
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 102]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(101)));
        let structure = (Kind::Tv, KindSource::Structure, false);
        let kind_of = |plan: &Plan| (plan.kind, plan.kind_source, plan.evidence.kind_lookup_pending);

        // A TheDiscDB record in hand, even one that states no kind.
        let no_kind: DiscDbRecord = serde_json::from_value(json!({"titles": []})).unwrap();
        let lookups =
            LookupInputs { discdb_by_fingerprint: Some(&no_kind), ..searched(name.as_ref(), &search, Some(&record)) };
        assert_eq!(kind_of(&plan_with(&disc, lookups)), structure);

        // Two plausible results.
        let two = search_json(&[
            ("movie", 501, "Made Up Film", "Made Up Film", "2015-01-01"),
            ("movie", 502, "Made Up Film", "Made Up Film", "1990-01-01"),
        ]);
        let two = parse_search(&two, "search.json").unwrap();
        assert_eq!(kind_of(&plan_with(&disc, searched(name.as_ref(), &two, Some(&record)))), structure);

        // A film whose running time no group fits, and one without a running time.
        for runtime in [Some(130), Some(95), None] {
            let other = made_up_film(runtime);
            let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&other)));
            assert_eq!(kind_of(&plan), structure, "{runtime:?}");
        }

        // The record of another identity than the one plausible result, or none.
        let text = tmdb_movie_json(777, "Other", "Other", "2001-01-01", "en", Some(101));
        let another = parse_movie(&text, "m.json").unwrap();
        assert_eq!(kind_of(&plan_with(&disc, searched(name.as_ref(), &search, Some(&another)))), structure);
        assert_eq!(kind_of(&plan_with(&disc, searched(name.as_ref(), &search, None))), structure);

        // A show's record with no episode running time.
        let film = made_disc(false, "SHOW", &[made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG)]);
        let show_name = disc_name(None, film.volume_label.as_deref());
        let shows = show_search();
        let untimed = show_of(&[None, None]);
        let plan = plan_with(&film, searched(show_name.as_ref(), &shows, Some(&untimed)));
        assert_eq!(kind_of(&plan), (Kind::Movie, KindSource::Default, false));

        // A generic name is never searched.
        let generic_disc = plain_disc("DISC_1", &[100, 101, 102]);
        let generic = disc_name(None, generic_disc.volume_label.as_deref());
        assert!(generic.as_ref().is_some_and(|name| name.generic));
        let disc_1 = parse_search(&search_json(&[("movie", 501, "Disc 1", "Disc 1", "2015-01-01")]), "s.json").unwrap();
        let text = tmdb_movie_json(501, "Disc 1", "Disc 1", "2015-01-01", "en", Some(101));
        let film_1 = parse_movie(&text, "m.json").unwrap();
        let plan = plan_with(&generic_disc, searched(generic.as_ref(), &disc_1, Some(&film_1)));
        assert_eq!(kind_of(&plan), structure);

        // The owner's kind: the match is not read, and no mark is set even with a lookup pending.
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let owner_film = Overrides { identity: Some(movie_id(501)), ..Overrides::default() };
        let designs = plain_disc("MADE_UP_FILM", &[100, 101, 115]);
        let fits = made_up_film(Some(115));
        let pending = LookupInputs { tmdb_pending: true, ..searched(name.as_ref(), &search, Some(&fits)) };
        let mut answered = inputs(&designs, pending, &settings, &library);
        answered.overrides = Some(&owner_film);
        let plan = run(&answered);
        assert_eq!(kind_of(&plan), (Kind::Movie, KindSource::Owner, false));
        assert!(!plan.evidence.sentences.contains(&HELD_BY_TMDB_MATCH.to_string()));
        assert!(!plan.evidence.sentences.contains(&KIND_LOOKUP_PENDING.to_string()));
    }

    #[test]
    fn a_pending_lookup_marks_the_plan_and_a_closed_match_marks_it_the_same_way() {
        // T44-R12 (Z4-33), Review Focus 3: no TheDiscDB record in hand and a lookup pending, so the match could not be
        // read; the kind is structure's and the plan says so. Told so, a plan with every answer in hand is the same.
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 102]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(101)));
        let tmdb_pending = LookupInputs { tmdb_pending: true, ..searched(name.as_ref(), &search, None) };
        let discdb_pending = LookupInputs { discdb_pending: true, ..searched(name.as_ref(), &search, Some(&record)) };
        let in_hand = searched(name.as_ref(), &search, Some(&record));
        let closed = LookupInputs { kind_match_record: Some(KindMatchRecord::Pending), ..in_hand };
        let mut plans = Vec::new();
        for lookups in [tmdb_pending, discdb_pending, closed] {
            let plan = plan_with(&disc, lookups);
            assert_eq!((plan.kind, plan.kind_source), (Kind::Tv, KindSource::Structure));
            assert!(plan.evidence.kind_lookup_pending);
            assert_eq!(
                plan.evidence.sentences.iter().filter(|sentence| *sentence == KIND_LOOKUP_PENDING).count(),
                1,
                "{:?}",
                plan.evidence.sentences
            );
            plans.push(plan);
        }
        assert_eq!(plans[0].titles, plans[2].titles);

        // The refresh with the record in hand keeps the kind, the source and the mark.
        let settings = Settings::default();
        let answered = searched(name.as_ref(), &search, Some(&record));
        let refreshed = refresh_identity(&plans[0], &answered, &settings, None);
        assert_eq!((refreshed.kind, refreshed.kind_source), (Kind::Tv, KindSource::Structure));
        assert!(refreshed.evidence.kind_lookup_pending);
        assert!(!refreshed.evidence.kind_match_fit);
        assert_eq!(refreshed.titles, plans[0].titles);
    }

    #[test]
    fn a_plan_made_again_follows_the_earlier_plans_mark() {
        // T44-R12, Review Focus 4, T44-E2: a plan made again follows the earlier plan's record of the kind's match.
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 102]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(101)));
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let answers = Overrides::default();
        let again_with = |earlier: &Plan, lookups: LookupInputs<'_>| {
            let mut again = inputs(&disc, lookups, &settings, &library);
            again.overrides = Some(&answers);
            again.earlier = Some(earlier);
            run(&again)
        };
        let in_hand = || searched(name.as_ref(), &search, Some(&record));
        let pending = || LookupInputs { tmdb_pending: true, ..searched(name.as_ref(), &search, None) };
        let count = |plan: &Plan, sentence: &str| plan.evidence.sentences.iter().filter(|s| *s == sentence).count();

        // An earlier plan with the mark: no match read, the mark and its sentence once.
        let marked = plan_with(&disc, pending());
        assert!(marked.evidence.kind_lookup_pending);
        let again = again_with(&marked, in_hand());
        assert_eq!((again.kind, again.kind_source), (Kind::Tv, KindSource::Structure));
        assert!(again.evidence.kind_lookup_pending);
        assert_eq!(count(&again, KIND_LOOKUP_PENDING), 1, "{:?}", again.evidence.sentences);
        assert!(!again.evidence.sentences.contains(&matched("a movie")), "{:?}", again.evidence.sentences);
        assert!(!again.evidence.kind_match_fit);

        // An earlier plan as the earlier build wrote it: no mark, source structure, kind TV. The answers have since
        // arrived; the match is not read, so the evidence and the identity's reviews are made under TV, and the film
        // identity on a TV plan holds it with identity_ambiguous (the kind contradiction), as before.
        let structure_only = plan_with(&disc, LookupInputs { name: name.as_ref(), ..LookupInputs::default() });
        assert_eq!((structure_only.kind, structure_only.kind_source), (Kind::Tv, KindSource::Structure));
        let value = serde_json::to_value(&structure_only).unwrap();
        assert!(value["evidence"].get("kind_lookup_pending").is_none());
        let earlier_build: Plan = serde_json::from_value(value).unwrap();
        let again = again_with(&earlier_build, in_hand());
        assert_eq!((again.kind, again.kind_source), (Kind::Tv, KindSource::Structure));
        assert_eq!((again.evidence.kind_lookup_pending, again.evidence.kind_match_fit), (false, false));
        assert_eq!(count(&again, &matched("a movie")), 0, "{:?}", again.evidence.sentences);
        assert_eq!(count(&again, HELD_BY_TMDB_MATCH), 0, "{:?}", again.evidence.sentences);
        assert_eq!(count(&again, KIND_LOOKUP_PENDING), 0, "{:?}", again.evidence.sentences);
        let contradiction = "the TMDb identity is a movie but the disc is planned as TV".to_string();
        assert!(again.evidence.sentences.contains(&contradiction), "{:?}", again.evidence.sentences);
        assert!(again.reviews.contains(&ReviewReason::IdentityAmbiguous), "{:?}", again.reviews);
        assert_eq!(again.titles, earlier_build.titles);

        // The same earlier plan made again while a lookup is pending: no mark and no sentence.
        let again = again_with(&earlier_build, pending());
        assert!(!again.evidence.kind_lookup_pending);
        assert_eq!(count(&again, KIND_LOOKUP_PENDING), 0, "{:?}", again.evidence.sentences);

        // An earlier plan whose kind the match gave: the match is read again.
        let matched_first = plan_with(&disc, in_hand());
        assert_eq!((matched_first.kind, matched_first.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        let again = again_with(&matched_first, in_hand());
        assert_eq!((again.kind, again.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!(count(&again, &matched("a movie")), 1, "{:?}", again.evidence.sentences);
        assert!(!again.reviews.contains(&ReviewReason::IdentityAmbiguous), "{:?}", again.reviews);
        assert_eq!((again.evidence.kind_lookup_pending, again.evidence.kind_match_fit), (false, true));
        // Made again while a lookup is pending, the record `Fit` still reads the match: no mark and no sentence.
        let pending_in_hand = LookupInputs { tmdb_pending: true, ..in_hand() };
        let again = again_with(&matched_first, pending_in_hand);
        assert_eq!((again.kind, again.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        assert_eq!((again.evidence.kind_lookup_pending, again.evidence.kind_match_fit), (false, true));
        assert_eq!(count(&again, KIND_LOOKUP_PENDING), 0, "{:?}", again.evidence.sentences);
    }

    /// Answers that give titles 1 to 3 these roles.
    fn three_roles(roles: [TitleRole; 3]) -> Overrides {
        let [first, second, third] = roles;
        title_roles(&[(1, first), (2, second), (3, third)])
    }

    #[test]
    fn a_plan_made_again_from_its_own_result_is_the_same_plan() {
        // T44-E2 (made_again's invariant): the plan the match decided, answered with title roles, keeps the fresh
        // pass's `kind_match_fit` under the owner's source, and making it again with the same answers gives it again.
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 102]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(101)));
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let first = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((first.kind, first.kind_source), (Kind::Movie, KindSource::TmdbMatch));
        let again_with = |earlier: &Plan, answers: &Overrides| {
            let mut again = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
            again.overrides = Some(answers);
            again.earlier = Some(earlier);
            run(&again)
        };
        let cuts = three_roles([
            TitleRole::Feature,
            extended_cut(),
            TitleRole::Cut { edition: "Director's Cut".to_string() },
        ]);
        let once = again_with(&first, &cuts);
        assert_eq!((once.kind, once.kind_source), (Kind::Movie, KindSource::Owner));
        assert!(once.evidence.kind_match_fit);
        assert_eq!(again_with(&once, &cuts), once);

        // Answered with episode roles and no identity, the disc is the owner's TV, and that too is stable.
        let episodes = |number: u32| TitleRole::Episodes { season: 1, episodes: vec![number] };
        let shows = three_roles([episodes(1), episodes(2), episodes(3)]);
        let once = again_with(&first, &shows);
        assert_eq!((once.kind, once.kind_source), (Kind::Tv, KindSource::Owner));
        assert_eq!(again_with(&once, &shows), once);
    }

    #[test]
    fn a_title_the_answers_make_the_film_is_the_one_measured() {
        // PU-1: TMDb gives the film 150 min, so 75% is 112 min 30 s. Title 1 runs 120 min, title 2 110. The answers
        // first leave title 2 out, then make it the film in title 1's place: a real plan made again each time, then the
        // decision over it.
        let disc = plain_disc("MADE_UP_FILM", &[120, 110]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(150)));
        let (settings, library) = (Settings::default(), LibraryFacts::default());
        let again_with = |earlier: &Plan, answers: &Overrides| {
            let mut again = inputs(&disc, searched(name.as_ref(), &search, Some(&record)), &settings, &library);
            again.overrides = Some(answers);
            again.earlier = Some(earlier);
            run(&again)
        };
        let decided = |plan: &Plan, answers: &Overrides| {
            let planned = plan.wanted_titles().next().expect("a wanted title");
            let decision = decide(&DecisionInputs {
                plan,
                disc: &disc,
                planned,
                title: disc.title(planned.title).unwrap(),
                audio: AudioFacts::default(),
                subtitles: SubtitleFacts::default(),
                record: Some(&record),
                library: &library,
                rip_reviews: Vec::new(),
                read_errors: Vec::new(),
                overrides: Some(answers),
                remembered_differs: false,
                missing: Vec::new(),
                folder: None,
                settings: &settings,
            })
            .unwrap();
            (planned.title, decision.reviews.contains(&ReviewReason::FilmTooShort), decision.short)
        };
        let first = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!(first.titles.iter().map(|title| title.title).collect::<Vec<_>>(), vec![1, 2]);

        let long = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Ignored)]);
        let once = again_with(&first, &long);
        assert_eq!(once.titles[1].role, PlannedRole::NotWanted);
        assert_eq!(decided(&once, &long), (1, false, None));

        let short = title_roles(&[(1, TitleRole::Ignored), (2, TitleRole::Feature)]);
        let twice = again_with(&once, &short);
        assert_eq!(twice.titles[0].role, PlannedRole::NotWanted);
        assert_eq!(decided(&twice, &short), (2, true, Some(ShortFilm { seconds: 6600, runtime_min: 150 })));

        // The other way round the film is long enough again.
        assert_eq!(decided(&again_with(&twice, &long), &long), (1, false, None));
    }

    /// The cinema version of MADE_UP_FILM, title 1, and an extended one, title 2, which their labels name.
    fn two_versions(cinema: &str, extended: &str) -> Disc {
        made_disc(
            true,
            "MADE_UP_FILM",
            &[
                made(1, cinema, "16", "00001.mpls", "1", "30000000000", "FPL_MainFeature", ENG),
                made(2, extended, "16", "00002.mpls", "2", "31000000000", "FPL_MainFeature_EXT", ENG),
            ],
        )
    }

    /// The settings of a job whose answers are today's rules, but for this one about versions.
    fn versions(cuts: Cuts) -> Settings {
        Settings { keep: Some(Keep { cuts: Some(cuts), ..todays_answers() }), ..Settings::default() }
    }

    /// The plan of `disc` with these lookups under these settings, made again from `earlier` when it is given.
    fn plan_under(
        disc: &Disc,
        settings: &Settings,
        lookups: LookupInputs<'_>,
        answers: Option<&Overrides>,
        earlier: Option<&Plan>,
    ) -> Plan {
        let library = LibraryFacts::default();
        run(&PlanInputs { overrides: answers, earlier, ..inputs(disc, lookups, settings, &library) })
    }

    /// The titles that the plan wants, and what holds the first of them for `film_too_short` against `record`.
    fn measured(
        disc: &Disc,
        settings: &Settings,
        plan: &Plan,
        record: &TmdbRecord,
        answers: Option<&Overrides>,
    ) -> (Vec<u32>, Option<ShortFilm>) {
        let planned = plan.wanted_titles().next().expect("a wanted title");
        let decision = decide(&DecisionInputs {
            plan,
            disc,
            planned,
            title: disc.title(planned.title).unwrap(),
            audio: AudioFacts::default(),
            subtitles: SubtitleFacts::default(),
            record: Some(record),
            library: &LibraryFacts::default(),
            rip_reviews: Vec::new(),
            read_errors: Vec::new(),
            overrides: answers,
            remembered_differs: false,
            missing: Vec::new(),
            folder: None,
            settings,
        })
        .unwrap();
        assert_eq!(decision.reviews.contains(&ReviewReason::FilmTooShort), decision.short.is_some());
        (plan.wanted_titles().map(|title| title.title).collect(), decision.short)
    }

    /// The cinema version runs 2 h 24 min, which is 74% of the 3 h 14 min of the extended one.
    const CINEMA: u32 = 8640;
    const EXTENDED: u32 = 11_640;

    #[test]
    fn a_film_is_not_too_short_for_a_version_that_an_answer_leaves_out() {
        // PU-1 and KP3-E35: TMDb gives the time of the extended version, which the user's own answer leaves out.
        let disc = two_versions("2:24:00", "3:14:00");
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(194)));
        let known = || searched(name.as_ref(), &search, Some(&record));
        let cinema = versions(Cuts::Cinema);
        let short = |plan: &Plan, answers| measured(&disc, &cinema, plan, &record, answers);

        let first = plan_under(&disc, &cinema, known(), None, None);
        assert_eq!(short(&first, None), (vec![1], None));
        // TMDb answers after the plan was made.
        let pending = LookupInputs { name: name.as_ref(), tmdb_pending: true, ..LookupInputs::default() };
        let before = plan_under(&disc, &cinema, pending, None, None);
        assert_eq!(before.identity.tmdb, None);
        let refreshed = refresh_identity(&before, &known(), &cinema, None);
        assert_eq!(refreshed.identity.tmdb, Some(record.identity));
        assert_eq!(short(&refreshed, None), (vec![1], None));
        // The engine starts again and reads the plan from the job's file.
        let read: Plan = serde_json::from_str(&serde_json::to_string(&before).unwrap()).unwrap();
        assert_eq!(read, before);
        assert_eq!(short(&refresh_identity(&read, &known(), &cinema, None), None), (vec![1], None));
        // The plan is made again after the rip, and again from its own result (T34-R6).
        let nothing = Overrides::default();
        let mut earlier = before;
        for _ in 0..2 {
            let again = plan_under(&disc, &cinema, known(), Some(&nothing), Some(&earlier));
            assert_eq!(short(&again, Some(&nothing)), (vec![1], None));
            earlier = again;
        }
        assert_eq!(plan_under(&disc, &cinema, known(), Some(&nothing), Some(&earlier)), earlier);
        // What was ripped is what the earlier plan chose, so what it left out counts, whatever the pass finds now.
        let every = versions(Cuts::Every);
        let again = plan_under(&disc, &every, known(), Some(&nothing), Some(&first));
        assert_eq!(short(&again, Some(&nothing)), (vec![1], None));
    }

    #[test]
    fn half_a_film_whose_name_ends_in_marks_is_named_and_said_to_be_short_the_first_time() {
        // Finding H1 of phase 4b: a two-disc extended film, whose first disc holds 1 h 46 min of its 2 h 59 min.
        let disc = plain_disc("Made Up Film (EXT.) PT. 1", &[106]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(179)));
        let settings = Settings::default();
        let plan = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        assert_eq!((plan.identity.tmdb, plan.identity_confidence), (Some(movie_id(501)), 0.50));
        // The reasons are those of the same half film under its plain name (8.3 rule 4 asks about its title too).
        let plain = disc_name(None, Some("MADE_UP_FILM"));
        let as_plain = plan_with(&disc, searched(plain.as_ref(), &search, Some(&record)));
        assert_eq!(plan.reviews, vec![ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous]);
        assert_eq!((&plan.reviews, &plan.titles), (&as_plain.reviews, &as_plain.titles));
        let short = Some(ShortFilm { seconds: 6360, runtime_min: 179 });
        assert_eq!(measured(&disc, &settings, &plan, &record, None), (vec![1], short));
    }

    #[test]
    fn a_film_whose_every_version_is_too_short_is_held() {
        // The left-out version is the longest thing the disc holds of a film of 5 h, so the check names its length.
        let disc = two_versions("2:24:00", "3:14:00");
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = made_up_film_search();
        let cinema = versions(Cuts::Cinema);
        let held = |minutes: u32| {
            let record = made_up_film(Some(minutes));
            let plan = plan_under(&disc, &cinema, searched(name.as_ref(), &search, Some(&record)), None, None);
            measured(&disc, &cinema, &plan, &record, None)
        };
        assert_eq!(held(300), (vec![1], Some(ShortFilm { seconds: EXTENDED, runtime_min: 300 })));
        // The mark is main's: 75% of 259 min is 3:14:15, and 75% of 258 min is 3:13:30.
        assert_eq!(held(259), (vec![1], Some(ShortFilm { seconds: EXTENDED, runtime_min: 259 })));
        assert_eq!(held(258), (vec![1], None));
        // With every version filed the same films are held.
        let every = versions(Cuts::Every);
        let record = made_up_film(Some(300));
        let plan = plan_under(&disc, &every, searched(name.as_ref(), &search, Some(&record)), None, None);
        let short = Some(ShortFilm { seconds: EXTENDED, runtime_min: 300 });
        assert_eq!(measured(&disc, &every, &plan, &record, None), (vec![1, 2], short));
    }

    #[test]
    fn titles_named_in_review_are_measured_alone_and_a_film_with_every_version() {
        let disc = two_versions("2:24:00", "3:14:00");
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, own) = (made_up_film_search(), made_up_film(Some(194)));
        let cinema = versions(Cuts::Cinema);
        let first = plan_under(&disc, &cinema, searched(name.as_ref(), &search, Some(&own)), None, None);
        let answered = |record: &TmdbRecord, answers: &Overrides| {
            let lookups = searched(name.as_ref(), &search, Some(record));
            let again = plan_under(&disc, &cinema, lookups, Some(answers), Some(&first));
            assert_eq!(again.identity.tmdb, Some(record.identity));
            measured(&disc, &cinema, &again, record, Some(answers))
        };
        // The user says which title is the film, so that title is measured and no other.
        let titles = title_roles(&[(1, TitleRole::Feature)]);
        let alone = |runtime_min| (vec![1], Some(ShortFilm { seconds: CINEMA, runtime_min }));
        assert_eq!(answered(&own, &titles), alone(194));
        // They name another film and no title: the version left out may be the one that TMDb gives the time of.
        let another = |minutes: u32| {
            let json = tmdb_movie_json(502, "Another Film", "Another Film", "2016-01-01", "en", Some(minutes));
            parse_movie(&json, "movie.json").unwrap()
        };
        let film = Overrides { identity: Some(movie_id(502)), ..Overrides::default() };
        assert_eq!(answered(&another(240), &film), (vec![1], None));
        let both_short = Some(ShortFilm { seconds: EXTENDED, runtime_min: 300 });
        assert_eq!(answered(&another(300), &film), (vec![1], both_short));
        // Another film and the title: the title alone again.
        let film_and_title = Overrides { titles: titles.titles.clone(), ..film };
        assert_eq!(answered(&another(240), &film_and_title), alone(240));
    }

    #[test]
    fn a_plan_lists_a_version_left_out_only_where_an_answer_leaves_one_out() {
        let key = "versions_left_out";
        let disc = two_versions("2:24:00", "3:14:00");
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(194)));
        let written = |disc: &Disc, settings: &Settings| {
            let plan = plan_under(disc, settings, searched(name.as_ref(), &search, Some(&record)), None, None);
            let value = serde_json::to_value(&plan).unwrap();
            assert_eq!(serde_json::from_value::<Plan>(value.clone()).unwrap(), plan);
            value
        };
        // A job from before the choices has no such key, and neither has one that keeps every version.
        for settings in [Settings::default(), versions(Cuts::Every)] {
            assert_eq!(written(&disc, &settings).get(key), None, "{:?}", settings.keep);
        }
        // Two variants of one cut run equally long, so the one that is not ripped is not listed.
        let variants = written(&orphanage(), &versions(Cuts::Cinema));
        assert_eq!((variants["titles"].as_array().unwrap().len(), variants.get(key)), (1, None));
        assert_eq!(written(&disc, &versions(Cuts::Cinema))[key], json!([[2, EXTENDED]]));
        assert_eq!(written(&disc, &versions(Cuts::Longest))[key], json!([[1, CINEMA]]));
        // Rule 3 leaves versions out itself, without a name (KP2-R1).
        let by_clips = made_disc(
            false,
            "MADE_UP_FILM",
            &[
                made(1, "3:14:00", "16", "00001.mpls", "1,2,3,4", "31000000000", "", ENG),
                made(2, "2:24:00", "16", "00002.mpls", "1,2,9", "30000000000", "", ENG),
            ],
        );
        assert_eq!(written(&by_clips, &versions(Cuts::Longest))[key], json!([[2, CINEMA]]));
        assert_eq!(written(&by_clips, &Settings::default()).get(key), None);
    }

    #[test]
    fn the_record_given_in_the_lookups_is_followed_without_an_earlier_plan() {
        // T44-E2: `kind_match_record` is followed instead of deciding afresh.
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 102]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let (search, record) = (made_up_film_search(), made_up_film(Some(101)));
        let count = |plan: &Plan| plan.evidence.sentences.iter().filter(|s| *s == KIND_LOOKUP_PENDING).count();
        let with = |given: KindMatchRecord, tmdb_pending: bool| {
            let lookups = searched(name.as_ref(), &search, Some(&record));
            plan_with(&disc, LookupInputs { kind_match_record: Some(given), tmdb_pending, ..lookups })
        };
        let summary = |plan: &Plan| {
            (plan.kind, plan.kind_source, plan.evidence.kind_lookup_pending, plan.evidence.kind_match_fit, count(plan))
        };
        // Fit: the match is read whatever is pending.
        for pending in [false, true] {
            let fit = with(KindMatchRecord::Fit, pending);
            assert_eq!(summary(&fit), (Kind::Movie, KindSource::TmdbMatch, false, true, 0));
        }
        // Pending: no match, the mark and its sentence once.
        assert_eq!(summary(&with(KindMatchRecord::Pending, false)), (Kind::Tv, KindSource::Structure, true, false, 1));
        // No: no match, no mark, no sentence, though the inputs would fit, also with a lookup pending.
        for pending in [false, true] {
            let none = with(KindMatchRecord::No, pending);
            assert_eq!(summary(&none), (Kind::Tv, KindSource::Structure, false, false, 0));
        }
        // Fit where the inputs no longer fit (no record in hand): no match, no mark, no sentence.
        let no_record = searched(name.as_ref(), &search, None);
        let lookups = LookupInputs { kind_match_record: Some(KindMatchRecord::Fit), ..no_record };
        assert_eq!(summary(&plan_with(&disc, lookups)), (Kind::Tv, KindSource::Structure, false, false, 0));
    }

    #[test]
    fn the_mark_is_written_only_when_set_and_an_earlier_plan_reads() {
        let disc = plain_disc("MADE_UP_FILM", &[100, 101, 102]);
        let name = disc_name(None, disc.volume_label.as_deref());
        let search = made_up_film_search();
        let unmarked = plan_with(&disc, LookupInputs { name: name.as_ref(), ..LookupInputs::default() });
        assert!(!unmarked.evidence.kind_lookup_pending);
        let value = serde_json::to_value(&unmarked).unwrap();
        let keys: Vec<&str> = value["evidence"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            ["name", "candidates", "groups", "rivals", "title_rule", "labels", "discdb_matches", "runtime", "sentences"]
        );
        assert_eq!(serde_json::from_value::<Plan>(value).unwrap(), unmarked);
        let marked = plan_with(&disc, LookupInputs { tmdb_pending: true, ..searched(name.as_ref(), &search, None) });
        let value = serde_json::to_value(&marked).unwrap();
        assert_eq!(value["evidence"]["kind_lookup_pending"], json!(true));
        assert!(value["evidence"].get("kind_match_fit").is_none());
        assert_eq!(serde_json::from_value::<Plan>(value).unwrap(), marked);
        // T44-E2: a first plan the match decided has `kind_match_fit` true, and only that key.
        let record = made_up_film(Some(101));
        let fit = plan_with(&disc, searched(name.as_ref(), &search, Some(&record)));
        let value = serde_json::to_value(&fit).unwrap();
        assert_eq!(value["evidence"]["kind_match_fit"], json!(true));
        assert!(value["evidence"].get("kind_lookup_pending").is_none());
        assert_eq!(serde_json::from_value::<Plan>(value).unwrap(), fit);
        // The record each plan carries.
        assert_eq!(
            [&unmarked, &marked, &fit].map(|plan| plan.evidence.kind_match_record()),
            [KindMatchRecord::No, KindMatchRecord::Pending, KindMatchRecord::Fit]
        );
    }

    #[test]
    fn the_kind_sentences_are_the_plans_words() {
        assert_eq!(
            KIND_LOOKUP_PENDING,
            "the kind's TMDb match could not be read: a lookup was pending when the plan was made (phase 4 design, \
             part 10)"
        );
        assert_eq!(
            HELD_BY_TMDB_MATCH,
            "the TMDb match makes the disc a film where structure, the name or a play-all would have made it TV, so \
             the plan is held at 0.60 for review (phase 4 design, part 10)"
        );
        assert_eq!(matched("a movie"), "the disc is a movie: one TMDb match fits (phase 4 design, part 10)");
        assert_eq!(kind_source_words(KindSource::TmdbMatch), "one TMDb match fits (phase 4 design, part 10)");
    }

    #[test]
    fn extraction_and_remux_need_the_files_plus_5_percent() {
        assert_eq!(write_bytes_needed(0), 0);
        assert_eq!(write_bytes_needed(1), 2);
        assert_eq!(write_bytes_needed(20), 21);
        assert_eq!(write_bytes_needed(100), 105);
        assert_eq!(write_bytes_needed(101), 107);
        assert_eq!(write_bytes_needed(u64::MAX), u64::MAX);
    }

    // What-to-keep plan 6: the extras in the plan (the what-to-keep design, part 9.5).

    use crate::lookup::discdb::ItemType;
    use crate::plan::extras::ExtraKind;

    /// The settings of a job whose answers are today's rules, but for this one about extras.
    fn answered_extras(extras: KeepOrLeave) -> Settings {
        Settings { keep: Some(Keep { extras: Some(extras), ..todays_answers() }), ..Settings::default() }
    }

    fn keeping_extras() -> Settings {
        answered_extras(KeepOrLeave::Keep)
    }

    fn extra(kind: ExtraKind, name: Option<&str>) -> PlannedRole {
        PlannedRole::Extra { kind, name: name.map(str::to_string) }
    }

    /// An extra that TheDiscDB does not describe.
    fn nameless() -> PlannedRole {
        extra(ExtraKind::Other, None)
    }

    /// The plan's titles in order, each with its role.
    fn roles_of(plan: &Plan) -> Vec<(u32, PlannedRole)> {
        plan.titles.iter().map(|title| (title.title, title.role.clone())).collect()
    }

    fn keys_of(plan: &Plan) -> Vec<&str> {
        plan.titles.iter().map(|title| title.key.as_str()).collect()
    }

    /// A film of 100 minutes, title 1, and two extras, titles 2 and 3. Title 5 has no sound, title 9 repeats one clip.
    fn film_with_extras() -> Disc {
        made_disc(
            false,
            "MADE_UP_FILM",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG),
                made(2, "0:10:00", "4", "00002.mpls", "2", "1000000000", "", ENG),
                made(3, "0:02:30", "1", "00003.mpls", "3", "200000000", "", ENG),
                made(5, "0:05:00", "1", "00005.mpls", "5", "100000000", "", &[]),
                made(9, "0:04:00", "2", "00009.mpls", "9,9", "100000000", "", ENG),
            ],
        )
    }

    /// TheDiscDB's record of `film_with_extras`: disc 2 of the film with TMDb's ID 501, with a name for both extras.
    fn extras_database() -> DiscDbRecord {
        let title = |index: u32, length: &str, name: &str, item_type: &str| {
            json!({"index": index, "source_file": format!("{index:05}.mpls"), "segment_map": index.to_string(),
                "duration": length, "item": {"title": name, "type": item_type}})
        };
        serde_json::from_value(json!({
            "media": {"title": "Made Up Film", "type": "Movie", "external_ids": {"tmdb": "501"}},
            "disc": {"index": 2},
            "titles": [
                title(1, "1:40:00", "Made Up Film", "MainMovie"),
                title(2, "0:10:00", "Making the Film", "Featurette"),
                title(3, "0:02:30", "Teaser", "Trailer")
            ]
        }))
        .unwrap()
    }

    /// The lookups of a disc that TheDiscDB knows by its fingerprint.
    fn known(record: &DiscDbRecord) -> LookupInputs<'_> {
        LookupInputs { discdb_by_fingerprint: Some(record), ..LookupInputs::default() }
    }

    /// Five rival titles of 130 minutes, 1 to 5, and four extras of ten minutes, 6 to 9: a film in copy mode.
    fn five_cuts_with_extras() -> Disc {
        let playlists: Vec<String> = (1..=9).map(|number| format!("{number:05}.mpls")).collect();
        let segments: Vec<String> = (1..=9).map(|number| number.to_string()).collect();
        let titles: Vec<Made<'_>> = (0..9)
            .map(|at| {
                let (length, chapters, size) = match at < 5 {
                    true => ("2:10:00", "20", "40000000000"),
                    false => ("0:10:00", "4", "1000000000"),
                };
                made(at as u32 + 1, length, chapters, &playlists[at], &segments[at], size, "", ENG)
            })
            .collect();
        made_disc(false, "FIVE_CUTS", &titles)
    }

    #[test]
    fn extras_come_last_and_change_neither_mode_nor_candidates() {
        let disc = film_with_extras();
        let made_with = |settings: &Settings| plan_under(&disc, settings, LookupInputs::default(), None, None);
        let (kept, left_out) = (made_with(&keeping_extras()), made_with(&answered_extras(KeepOrLeave::LeaveOut)));
        let film = planned("t00-00001", 1, feature(None), 6000, 30_000_000_000, Some("00001.mpls"));
        assert_eq!(left_out.titles, vec![film.clone()]);
        assert_eq!(
            kept.titles,
            vec![
                film,
                planned("t01-00002", 2, nameless(), 600, 1_000_000_000, Some("00002.mpls")),
                planned("t02-00003", 3, nameless(), 150, 200_000_000, Some("00003.mpls")),
            ]
        );
        assert_eq!((kept.mode, kept.title_confidence), (Mode::Direct, 0.85));
        assert_eq!((left_out.mode, left_out.title_confidence), (Mode::Direct, 0.85));
        assert_eq!(kept.reviews, left_out.reviews);
        // The mode's sentence counts the candidates.
        assert!(kept.evidence.sentences.contains(left_out.evidence.sentences.last().unwrap()));

        let numbers = |titles: &mut dyn Iterator<Item = &PlannedTitle>| titles.map(|one| one.title).collect::<Vec<_>>();
        assert_eq!(numbers(&mut kept.main_titles()), vec![1]);
        assert_eq!(numbers(&mut kept.extras()), vec![2, 3]);
        assert_eq!(numbers(&mut kept.wanted_titles()), vec![1, 2, 3]);

        // The film needs its own room. A title that is not wanted is ripped, so it counts.
        assert_eq!(staging_bytes_needed(&kept, 0), staging_bytes_needed(&left_out, 0));
        let mut not_wanted = left_out.clone();
        not_wanted.titles[0].role = PlannedRole::NotWanted;
        assert_eq!(staging_bytes_needed(&not_wanted, 0), staging_bytes_needed(&left_out, 0));
        assert_eq!(numbers(&mut not_wanted.main_titles()), Vec::<u32>::new());
    }

    #[test]
    fn an_extra_is_written_with_its_kind_and_the_name_it_has() {
        let teaser = json!({"role": "extra", "kind": "trailer", "name": "Teaser"});
        for (role, written) in [
            (extra(ExtraKind::Trailer, Some("Teaser")), teaser),
            (extra(ExtraKind::DeletedScene, None), json!({"role": "extra", "kind": "deleted_scene"})),
        ] {
            assert_eq!(serde_json::to_value(&role).unwrap(), written);
            assert_eq!(serde_json::from_value::<PlannedRole>(written).unwrap(), role);
        }
        let record = extras_database();
        let plan = plan_under(&film_with_extras(), &keeping_extras(), known(&record), None, None);
        let value = serde_json::to_value(&plan).unwrap();
        assert_eq!(serde_json::from_value::<Plan>(value).unwrap(), plan);
    }

    #[test]
    fn candidates_come_before_extras_when_the_film_is_not_settled() {
        const FRA: &[&[(u32, &str)]] = &[FRA_AC3];
        let disc = made_disc(
            false,
            "THREE_RIVALS",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG),
                made(2, "0:10:00", "4", "00002.mpls", "2", "1000000000", "", ENG),
                made(3, "1:40:00", "16", "00003.mpls", "1", "31000000000", "", SPA),
                made(4, "0:05:00", "2", "00004.mpls", "4", "500000000", "", ENG),
                made(5, "1:40:00", "16", "00005.mpls", "1", "32000000000", "", FRA),
            ],
        );
        // Three candidates are within the limit, five titles would not be.
        let settings = Settings { direct_candidates_max: 3, ..keeping_extras() };
        let plan = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        assert_eq!((plan.title_confidence, plan.mode), (0.60, Mode::Direct));
        let film = || feature(None);
        assert_eq!(roles_of(&plan), vec![(1, film()), (3, film()), (5, film()), (2, nameless()), (4, nameless())]);
        assert_eq!(keys_of(&plan), vec!["t00-00001", "t01-00003", "t02-00005", "t03-00002", "t04-00004"]);
    }

    #[test]
    fn a_disc_without_a_film_has_no_extras() {
        // Its many chapters make title 1 a menu loop for the film's rules. The rule of the extras does not ask that.
        let disc = made_disc(
            false,
            "SHORT_REELS",
            &[
                made(1, "0:10:00", "40", "00001.mpls", "1", "1000000000", "", ENG),
                made(2, "0:05:00", "1", "00002.mpls", "2", "100000000", "", &[]),
            ],
        );
        let extra_of_the_user = title_roles(&[(1, TitleRole::Extra)]);
        for answers in [None, Some(&extra_of_the_user)] {
            let plan = plan_under(&disc, &keeping_extras(), LookupInputs::default(), answers, None);
            assert_eq!(plan.titles, vec![], "{answers:?}");
            assert!(!plan.notes.iter().any(|noted| noted.note == Note::ExtraLeftOut), "{:?}", plan.notes);
        }
    }

    #[test]
    fn extras_left_out_change_no_plan() {
        let (record, search, show) = (extras_database(), show_search(), show_record(1));
        let discs = [film_with_extras(), five_cuts_with_extras(), orphanage(), episodes_disc("SHOW_S1_D2", true)];
        for disc in &discs {
            let name = disc_name(None, disc.volume_label.as_deref());
            let lookups = [
                LookupInputs { name: name.as_ref(), ..LookupInputs::default() },
                LookupInputs { name: name.as_ref(), ..known(&record) },
                searched(name.as_ref(), &search, Some(&show)),
            ];
            for given in lookups {
                let written = |settings: &Settings| {
                    serde_json::to_string_pretty(&plan_under(disc, settings, given.clone(), None, None)).unwrap()
                };
                let without_an_answer = Settings { keep: Some(todays_answers()), ..Settings::default() };
                let left_out = written(&answered_extras(KeepOrLeave::LeaveOut));
                assert_eq!(written(&without_an_answer), left_out);
                for text in [left_out, written(&Settings::default())] {
                    assert!(!text.contains("extra") && !text.contains("disc_number"), "{text}");
                }
            }
        }
    }

    #[test]
    fn loops_are_named_in_one_note() {
        let said = |disc: &Disc, settings: &Settings, answers: Option<&Overrides>| -> Vec<String> {
            let plan = plan_under(disc, settings, LookupInputs::default(), answers, None);
            let loops = plan.notes.into_iter().filter(|noted| noted.note == Note::ExtraLeftOut);
            loops.map(|noted| noted.detail).collect()
        };
        let mut disc = film_with_extras();
        let both = "titles 5 and 9 are no extras: no sound, or one clip repeated";
        assert_eq!(said(&disc, &keeping_extras(), None), vec![both]);
        assert_eq!(said(&disc, &answered_extras(KeepOrLeave::LeaveOut), None), Vec::<String>::new());
        // The user's own word for title 9 counts.
        let answers = title_roles(&[(1, TitleRole::Feature), (9, TitleRole::Extra)]);
        let one = "title 5 is no extra: no sound, or one clip repeated";
        assert_eq!(said(&disc, &keeping_extras(), Some(&answers)), vec![one]);
        disc.titles.remove(&9);
        assert_eq!(said(&disc, &keeping_extras(), None), vec![one]);
        disc.titles.remove(&5);
        assert_eq!(said(&disc, &keeping_extras(), None), Vec::<String>::new());
    }

    #[test]
    fn a_long_title_that_counts_as_an_extra_is_not_said_to_be_left_out() {
        let disc = made_disc(
            false,
            "MADE_UP_FILM",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1,2,3,4", "30000000000", "", ENG),
                made(2, "1:20:00", "12", "00002.mpls", "9", "20000000000", "", ENG),
            ],
        );
        let left_out = "title 2 is 80 minutes long but shares too few clips with title 1 to be a version, so it \
                        counts as an extra";
        // Whether it is an extra is not decided there.
        let no_version = "title 2 is 80 minutes long but shares too few clips with title 1, so it is no version of the \
                          movie";
        for (extras, titles) in [(KeepOrLeave::LeaveOut, 1), (KeepOrLeave::Keep, 2)] {
            let plan = plan_under(&disc, &answered_extras(extras), LookupInputs::default(), None, None);
            assert_eq!(plan.titles.len(), titles, "{extras:?}");
            let kept = extras == KeepOrLeave::Keep;
            let of_titles = plan.notes.iter().filter(|one| one.note == Note::TitleLeftOut);
            let notes: Vec<&str> = of_titles.map(|one| one.detail.as_str()).collect();
            assert_eq!(notes, if kept { vec![] } else { vec![left_out] });
            let sentences = &plan.evidence.sentences;
            assert_eq!(sentences.iter().any(|sentence| sentence == no_version), kept, "{sentences:?}");
            assert!(!sentences.iter().any(|sentence| sentence.contains("counts as an extra")), "{sentences:?}");
        }
    }

    #[test]
    fn what_repeats_the_film_is_said_in_the_evidence() {
        let disc = made_disc(
            false,
            "MADE_UP_FILM",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1,2,3,4", "30000000000", "", ENG),
                made(2, "0:20:00", "4", "00002.mpls", "2", "5000000000", "", ENG),
            ],
        );
        let plan = plan_under(&disc, &keeping_extras(), LookupInputs::default(), None, None);
        assert_eq!(roles_of(&plan), vec![(1, feature(None))]);
        let why = "title 2 is no extra: it is a part of what is filed";
        assert!(plan.evidence.sentences.iter().any(|sentence| sentence == why), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn a_version_that_an_answer_leaves_out_is_no_extra() {
        let disc = made_disc(
            false,
            "MADE_UP_FILM",
            &[
                made(1, "2:10:00", "16", "00001.mpls", "1,2,3,4", "31000000000", "", ENG),
                made(2, "1:40:00", "16", "00002.mpls", "1,2,9", "30000000000", "", ENG),
                made(3, "0:10:00", "4", "00003.mpls", "20", "1000000000", "", ENG),
            ],
        );
        let keep = Keep { cuts: Some(Cuts::Longest), ..keeping_extras().keep.unwrap() };
        let settings = Settings { keep: Some(keep), ..Settings::default() };
        let plan = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        assert_eq!(plan.versions_left_out, vec![(2, Some(6000))]);
        assert_eq!(roles_of(&plan), vec![(1, feature(None)), (3, nameless())]);
    }

    #[test]
    fn a_fallback_from_the_copy_keeps_the_extras() {
        let disc = five_cuts_with_extras();
        let copy = plan_under(&disc, &keeping_extras(), LookupInputs::default(), None, None);
        assert_eq!((copy.mode, copy.titles.len()), (Mode::Copy, 9));
        let fallen = fallen_back(&copy, 2).expect("the plan has a film");
        assert_eq!(keys_of(&fallen), ["t00-00001", "t01-00002", "t05-00006", "t06-00007", "t07-00008", "t08-00009"]);
        let titles = [&copy.titles[..2], &copy.titles[5..]].concat();
        assert_eq!(fallen, Plan { mode: Mode::Direct, titles, ..copy.clone() });
        assert_eq!(fallen_back(&copy, 5).map(|plan| plan.titles), Some(copy.titles.clone()));
        assert_eq!(fallen_back(&copy, 0), None);
        // Extras alone are nothing to fall back to.
        let extras_alone = Plan { titles: copy.titles[5..].to_vec(), ..copy };
        assert_eq!(fallen_back(&extras_alone, 2), None);
    }

    /// A DVD of a show: title 6 plays the episodes, titles 8 to 10, in a row, title 7 runs 24 minutes, title 11 ten.
    fn show_on_a_dvd() -> Disc {
        let rows = [(6, "1:46:20"), (7, "0:24:00"), (8, "0:42:00"), (9, "0:33:20"), (10, "0:31:00"), (11, "0:10:00")];
        let numbers: Vec<String> = rows.iter().map(|(number, _)| format!("{number:02}")).collect();
        let attrs: Vec<[(u32, &str); 4]> = rows
            .iter()
            .zip(&numbers)
            .map(|((_, length), number)| [(8, "4"), (9, *length), (24, number.as_str()), (26, "1")])
            .collect();
        let streams: &[(u32, &[(u32, &str)])] = &[(0, DVD_VIDEO), (1, ENG_AC3)];
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            rows.iter().zip(&attrs).map(|((number, _), attrs)| (*number, attrs.as_slice(), streams)).collect();
        disc_of(&scan_text(DVD, &titles))
    }

    #[test]
    fn a_show_s_repeat_is_still_suggested_as_not_wanted() {
        let disc = show_on_a_dvd();
        let minutes = [42, 33, 31, 34, 37, 31];
        let episodes: Vec<(u32, &str, Option<u32>)> =
            (1..).zip(minutes).map(|(number, minutes)| (number, "", Some(minutes))).collect();
        let show = tmdb_tv_json(99, "Show", "2010-01-01", "en", &[(1, episodes.as_slice())]);
        let record = parse_tv(&show, "tv.json").unwrap();
        let answers = Overrides { identity: Some(show_id(99)), season: Some(1), ..Overrides::default() };
        let without = "the other titles fit TMDb's running times without it";
        for (extras, word) in [(KeepOrLeave::Keep, "an extra"), (KeepOrLeave::LeaveOut, "not wanted")] {
            let lookups = LookupInputs { record: Some(&record), ..LookupInputs::default() };
            let plan = plan_under(&disc, &answered_extras(extras), lookups, Some(&answers), None);
            let sentences = &plan.evidence.sentences;
            for said in [
                format!("title 6 suggested as not wanted: {without}"),
                format!("title 7 suggested as {word}: {without}"),
            ] {
                assert!(sentences.contains(&said), "{said}: {sentences:?}");
            }
            // Both stay episodes without a number, so the sheet asks for them.
            let main: BTreeMap<u32, PlannedRole> =
                plan.main_titles().map(|title| (title.title, title.role.clone())).collect();
            let expected: [(u32, &[u32]); 5] = [(6, &[]), (7, &[]), (8, &[1]), (9, &[2]), (10, &[3])];
            assert_eq!(main, expected.map(|(title, numbers)| (title, episode(Some(1), numbers, None))).into());
            let extras_planned: Vec<u32> = plan.extras().map(|title| title.title).collect();
            assert_eq!(extras_planned, if extras == KeepOrLeave::Keep { vec![11] } else { vec![] });
        }
    }

    #[test]
    fn episodes_without_a_number_are_no_extras() {
        // PU-15: nobody knows the first episode of disc 2, so no title has a number.
        let disc = made_disc(
            false,
            "MADE_UP_S1_D2",
            &[
                made(1, "0:44:00", "5", "00001.mpls", "1", "8000000000", "", ENG),
                made(2, "0:44:10", "5", "00002.mpls", "2", "8000000000", "", ENG),
                made(3, "0:44:20", "5", "00003.mpls", "3", "8000000000", "", ENG),
                made(4, "0:10:00", "4", "00004.mpls", "4", "1000000000", "", ENG),
            ],
        );
        let name = disc_name(None, disc.volume_label.as_deref());
        let lookups = LookupInputs { name: name.as_ref(), ..LookupInputs::default() };
        let plan = plan_under(&disc, &keeping_extras(), lookups, None, None);
        let numberless = || episode(Some(1), &[], None);
        assert_eq!(roles_of(&plan), vec![(1, numberless()), (2, numberless()), (3, numberless()), (4, nameless())]);
    }

    #[test]
    fn the_disc_s_number_stands_in_the_plan_only_with_extras() {
        let disc = film_with_extras();
        let name = disc_name(None, Some("MADE_UP_S1_D4"));
        assert_eq!(name.as_ref().and_then(|name| name.disc), Some(4));
        let database = extras_database();
        let numbered = |index: Option<i64>| {
            let mut record = database.clone();
            record.disc.as_mut().unwrap().index = index;
            record
        };
        let number_of = |settings: &Settings, record: Option<&DiscDbRecord>, name: Option<&DiscName>| {
            let lookups = LookupInputs { name, discdb_by_fingerprint: record, ..LookupInputs::default() };
            let plan = plan_under(&disc, settings, lookups, None, None);
            let written = serde_json::to_value(&plan).unwrap();
            assert_eq!(written.get("disc_number").and_then(serde_json::Value::as_i64), plan.disc_number);
            assert_eq!(written.get("disc_number").is_some(), plan.disc_number.is_some());
            plan.disc_number
        };
        let keep = keeping_extras();
        assert_eq!(number_of(&keep, Some(&numbered(Some(2))), name.as_ref()), Some(2));
        assert_eq!(number_of(&keep, Some(&numbered(Some(0))), name.as_ref()), Some(4));
        assert_eq!(number_of(&keep, Some(&numbered(None)), None), None);
        assert_eq!(number_of(&keep, None, name.as_ref()), Some(4));
        let leave_out = answered_extras(KeepOrLeave::LeaveOut);
        assert_eq!(number_of(&leave_out, Some(&numbered(Some(2))), name.as_ref()), None);
    }

    #[test]
    fn extras_keep_their_kind_and_lose_their_name_under_another_film() {
        // As the map's episode names, TheDiscDB's names are for the film that it names (F16).
        let (disc, settings, record) = (film_with_extras(), keeping_extras(), extras_database());
        let film = || (1, feature(None));
        let named = vec![
            film(),
            (2, extra(ExtraKind::Featurette, Some("Making the Film"))),
            (3, extra(ExtraKind::Trailer, Some("Teaser"))),
        ];
        let nameless = vec![film(), (2, extra(ExtraKind::Featurette, None)), (3, extra(ExtraKind::Trailer, None))];
        let first = plan_under(&disc, &settings, known(&record), None, None);
        assert_eq!(roles_of(&first), named);
        for (id, expected) in [(501, &named), (777, &nameless)] {
            let answers = Overrides { identity: Some(movie_id(id)), ..Overrides::default() };
            for earlier in [None, Some(&first)] {
                let plan = plan_under(&disc, &settings, known(&record), Some(&answers), earlier);
                assert_eq!(&roles_of(&plan), expected, "{id}");
            }
        }
    }

    /// `extras_database` as an entry without TMDb's ID, whose third title is an extra of no kind that has a
    /// folder of its own.
    fn entry_without_an_id() -> DiscDbRecord {
        let mut record = extras_database();
        record.media.as_mut().unwrap().external_ids.tmdb = None;
        record.titles[2].item.as_mut().unwrap().item_type = ItemType::Extra;
        record
    }

    /// The titles of `film_with_extras` as `entry_without_an_id` names them, or without the names.
    fn entry_roles(named: bool) -> Vec<(u32, PlannedRole)> {
        let name = |name: &'static str| Some(name).filter(|_| named);
        vec![
            (1, feature(None)),
            (2, extra(ExtraKind::Featurette, name("Making the Film"))),
            (3, extra(ExtraKind::Other, name("Teaser"))),
        ]
    }

    /// TMDb's record of the film `id` with this title.
    fn film_called(id: i64, title: &str) -> TmdbRecord {
        parse_movie(&tmdb_movie_json(id, title, title, "2001-02-03", "en", Some(100)), "movie.json").unwrap()
    }

    /// KP6-E22: an entry of TheDiscDB without a TMDb ID is of the film in hand when it has that film's title, whatever
    /// its letters and marks.
    #[test]
    fn an_entry_without_a_tmdb_id_names_the_extras_of_the_film_with_its_title() {
        let (disc, settings, record) = (film_with_extras(), keeping_extras(), entry_without_an_id());
        let first = plan_under(&disc, &settings, known(&record), None, None);
        assert_eq!(roles_of(&first), entry_roles(true));
        let (own, other) = (film_called(501, "MADE UP: Film"), film_called(777, "Another Film"));
        for (film, is_named) in [(&own, true), (&other, false)] {
            let lookups = || LookupInputs { record: Some(film), ..known(&record) };
            let answers = Overrides { identity: Some(film.identity), ..Overrides::default() };
            for earlier in [None, Some(&first)] {
                let plan = plan_under(&disc, &settings, lookups(), Some(&answers), earlier);
                assert_eq!(roles_of(&plan), entry_roles(is_named), "{}", film.title);
            }
        }
        // While TMDb's record is not there nobody can tell, so no name is taken.
        let answers = Overrides { identity: Some(movie_id(501)), ..Overrides::default() };
        let plan = plan_under(&disc, &settings, known(&record), Some(&answers), None);
        assert_eq!(roles_of(&plan), entry_roles(false));
    }

    /// A review that says the film again takes no name away, whatever the kind of the extra: the names in hand are of
    /// this film.
    #[test]
    fn an_extra_keeps_its_name_while_the_film_stays_the_same() {
        let (disc, settings, record) = (film_with_extras(), keeping_extras(), entry_without_an_id());
        let answers = Overrides { identity: Some(movie_id(501)), ..Overrides::default() };
        let film = film_called(501, "Made Up Film");
        let lookups = LookupInputs { record: Some(&film), ..known(&record) };
        let first = plan_under(&disc, &settings, lookups, Some(&answers), None);
        assert_eq!(roles_of(&first), entry_roles(true));
        // TMDb's record is gone from the job, so the plan made afresh has the kinds and no names.
        let again = plan_under(&disc, &settings, known(&record), Some(&answers), Some(&first));
        assert_eq!(again.identity.tmdb, first.identity.tmdb);
        assert_eq!(roles_of(&again), entry_roles(true));
        let another = Overrides { identity: Some(movie_id(777)), ..Overrides::default() };
        let plan = plan_under(&disc, &settings, known(&record), Some(&another), Some(&first));
        assert_eq!(roles_of(&plan), entry_roles(false));
    }

    /// KP6-E22: a plan made before TheDiscDB answered has extras without a name. The answer that the job waited for
    /// names them, as in a plan made with it, and changes no title.
    #[test]
    fn a_late_answer_names_the_extras_that_have_no_name() {
        let (disc, settings, record) = (film_with_extras(), keeping_extras(), extras_database());
        let whole = plan_under(&disc, &settings, known(&record), None, None);
        let early = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        assert_eq!(roles_of(&early), vec![(1, feature(None)), (2, nameless()), (3, nameless())]);
        let late = refresh_identity(&early, &known(&record), &settings, Some(&disc));
        assert_eq!(late.titles, whole.titles);
        // Without the scan the names stay away, and nothing else differs.
        let unread = refresh_identity(&early, &known(&record), &settings, None);
        assert_eq!(unread, Plan { titles: early.titles.clone(), ..late.clone() });
        // Once named, a second look changes nothing, and neither does one with no answer.
        assert_eq!(refresh_identity(&late, &known(&record), &settings, Some(&disc)).titles, late.titles);
        assert_eq!(refresh_identity(&late, &LookupInputs::default(), &settings, Some(&disc)).titles, late.titles);
        // A job without extras comes out as it did.
        let leave_out = answered_extras(KeepOrLeave::LeaveOut);
        let early = plan_under(&disc, &leave_out, LookupInputs::default(), None, None);
        let with = |scan| refresh_identity(&early, &known(&record), &leave_out, scan);
        assert_eq!(with(Some(&disc)), with(None));
        assert_eq!(with(Some(&disc)).titles, early.titles);
    }

    /// The names of a late answer are for the film that it names, by TMDb's ID or by the title (KP6-E22). Which titles
    /// are extras never changes, also when the answer calls one the film.
    #[test]
    fn a_late_answer_for_another_film_names_no_extra() {
        let (disc, settings) = (film_with_extras(), keeping_extras());
        let (with_id, without) = (extras_database(), entry_without_an_id());
        let (own, other) = (film_called(501, "Made Up Film"), film_called(777, "Another Film"));
        for (record, film, is_named) in
            [(&with_id, &own, true), (&with_id, &other, false), (&without, &own, true), (&without, &other, false)]
        {
            let answers = Overrides { identity: Some(film.identity), ..Overrides::default() };
            let pending = LookupInputs { record: Some(film), ..LookupInputs::default() };
            let early = plan_under(&disc, &settings, pending, Some(&answers), None);
            assert_eq!(roles_of(&early)[1..], [(2, nameless()), (3, nameless())]);
            assert_eq!(early.identity.step, IdentityStep::Reviewed);
            let answered = LookupInputs { record: Some(film), ..known(record) };
            let late = refresh_identity(&early, &answered, &settings, Some(&disc));
            let has_name = |planned: &PlannedTitle| matches!(&planned.role, PlannedRole::Extra { name: Some(_), .. });
            assert_eq!(late.extras().map(has_name).collect::<Vec<_>>(), [is_named; 2], "{}", film.title);
            let whole = plan_under(&disc, &settings, answered, Some(&answers), None);
            assert_eq!(roles_of(&late), roles_of(&whole), "{}", film.title);
        }
        // The user called title 2 an extra, and the answer calls it a film of its own.
        let mut calls_it_a_film = extras_database();
        calls_it_a_film.titles[1].item.as_mut().unwrap().item_type = ItemType::MainMovie;
        let early = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        let late = refresh_identity(&early, &known(&calls_it_a_film), &settings, Some(&disc));
        assert_eq!(roles_of(&late)[1], (2, extra(ExtraKind::Other, Some("Making the Film"))));
        assert_eq!(late.main_titles().map(|title| title.title).collect::<Vec<_>>(), [1]);
    }

    /// Two titles that play the same parts are one extra. The plan took the first, and the answer names the second.
    #[test]
    fn a_late_answer_names_an_extra_by_its_other_title() {
        let settings = keeping_extras();
        let disc = made_disc(
            false,
            "MADE_UP_FILM",
            &[
                made(1, "1:40:00", "16", "00001.mpls", "1", "30000000000", "", ENG),
                made(2, "0:10:00", "4", "00002.mpls", "2", "1000000000", "", ENG),
                made(4, "0:10:00", "4", "00004.mpls", "2", "1000000000", "", ENG),
            ],
        );
        let mut record = extras_database();
        record.titles.truncate(2);
        record.titles[1].source_file = Some("00004.mpls".to_string());
        let early = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        assert_eq!(roles_of(&early), vec![(1, feature(None)), (2, nameless())]);
        let late = refresh_identity(&early, &known(&record), &settings, Some(&disc));
        let named = extra(ExtraKind::Featurette, Some("Making the Film"));
        assert_eq!(roles_of(&late), vec![(1, feature(None)), (2, named)]);
    }

    #[test]
    fn an_extra_the_answers_do_not_name_stays_one() {
        let (disc, settings, record) = (film_with_extras(), keeping_extras(), extras_database());
        let mut first = plan_under(&disc, &settings, known(&record), None, None);
        // Title 2 was planned before TheDiscDB answered. The rule calls title 5 no extra, but an earlier answer did.
        first.titles[1].role = nameless();
        let word = extra(ExtraKind::Trailer, Some("Silent Teaser"));
        first.titles.push(planned("t03-00005", 5, word.clone(), 300, 100_000_000, Some("00005.mpls")));
        let answers = title_roles(&[(1, TitleRole::Feature)]);
        let again = plan_under(&disc, &settings, known(&record), Some(&answers), Some(&first));
        assert_eq!(ripped_facts(&again), ripped_facts(&first));
        let expected = vec![
            (1, feature(None)),
            (2, extra(ExtraKind::Featurette, Some("Making the Film"))),
            (3, extra(ExtraKind::Trailer, Some("Teaser"))),
            (5, word),
        ];
        assert_eq!(roles_of(&again), expected);
        // Only the title that an answer names is the user's.
        assert_eq!(again.titles.iter().map(|title| title.remembered).collect::<Vec<_>>(), [true, false, false, false]);
        assert_eq!((again.title_confidence, again.disc_number), (1.00, Some(2)));
        let twice = plan_under(&disc, &settings, known(&record), Some(&answers), Some(&again));
        assert_eq!(twice, again);
    }

    #[test]
    fn a_title_left_open_after_a_copy_becomes_an_extra_by_the_rule() {
        let (disc, settings) = (film_with_extras(), keeping_extras());
        let first = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        let offered = offering(&Plan { mode: Mode::Copy, titles: vec![], ..first }, &disc, &[1, 2, 3, 5, 9], false);
        assert!(offered.titles.iter().all(|title| title.role == PlannedRole::NotWanted));
        let film = title_roles(&[(1, TitleRole::Feature)]);
        let answered = |disc: &Disc, earlier: &Plan, answers: &Overrides| {
            let again = plan_under(disc, &settings, LookupInputs::default(), Some(answers), Some(earlier));
            assert_eq!(ripped_facts(&again), ripped_facts(earlier));
            let twice = plan_under(disc, &settings, LookupInputs::default(), Some(answers), Some(&again));
            assert_eq!(twice, again);
            roles_of(&again)
        };
        let not_wanted = || PlannedRole::NotWanted;
        assert_eq!(
            answered(&disc, &offered, &film),
            vec![(1, feature(None)), (2, nameless()), (3, nameless()), (5, not_wanted()), (9, not_wanted())]
        );

        // A copy of a film offers its candidates as the film. One that is not named is an extra too.
        let disc = five_cuts_with_extras();
        let copy = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        let roles = answered(&disc, &copy, &title_roles(&[(2, TitleRole::Feature)]));
        let expected: Vec<(u32, PlannedRole)> =
            (1..=9).map(|title| (title, if title == 2 { feature(None) } else { nameless() })).collect();
        assert_eq!(roles, expected);

        // One that only repeats the film is none.
        let disc = three_rivals_without_a_pick();
        let two = Settings { direct_candidates_max: 2, ..keeping_extras() };
        let copy = plan_under(&disc, &two, LookupInputs::default(), None, None);
        assert_eq!((copy.mode, copy.titles.len()), (Mode::Copy, 3));
        assert_eq!(answered(&disc, &copy, &film), vec![(1, feature(None)), (2, not_wanted()), (3, not_wanted())]);
    }

    #[test]
    fn the_word_extra_makes_one_and_says_nothing_about_film_or_show() {
        let (settings, record) = (keeping_extras(), extras_database());
        // The kind and the name are the rule's.
        let disc = film_with_extras();
        let first = plan_under(&disc, &settings, known(&record), None, None);
        let answers = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Extra), (5, TitleRole::Extra)]);
        let expected = vec![
            (1, feature(None)),
            (2, extra(ExtraKind::Featurette, Some("Making the Film"))),
            (3, extra(ExtraKind::Trailer, Some("Teaser"))),
        ];
        let again = plan_under(&disc, &settings, known(&record), Some(&answers), Some(&first));
        assert_eq!(roles_of(&again), expected);
        // Without an earlier plan title 5, which the rule passes over, is there too.
        let anew = plan_under(&disc, &settings, known(&record), Some(&answers), None);
        assert_eq!(roles_of(&anew), [expected, vec![(5, nameless())]].concat());
        let said = "title 5 is an extra";
        assert!(anew.evidence.sentences.iter().any(|sentence| sentence == said), "{:?}", anew.evidence.sentences);

        // Title 2 is another cut of title 1, so the rule calls it no extra.
        let disc = two_rival_cuts();
        let first = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        let answers = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Extra)]);
        for earlier in [None, Some(&first)] {
            let plan = plan_under(&disc, &settings, LookupInputs::default(), Some(&answers), earlier);
            assert_eq!(roles_of(&plan), vec![(1, feature(None)), (2, nameless())]);
            assert_eq!((plan.kind, plan.title_confidence), (Kind::Movie, 1.00));
        }

        let word = (2, TitleRole::Extra);
        let episodes = (3, TitleRole::Episodes { season: 1, episodes: vec![1] });
        assert_eq!(answered_kind(&title_roles(&[word.clone()])), None);
        assert_eq!(answered_kind(&title_roles(&[word.clone(), episodes])), Some(Kind::Tv));
        assert_eq!(answered_kind(&title_roles(&[word, (1, TitleRole::Feature)])), Some(Kind::Movie));
        let entry = TitleOverrideEntry { title: 2, role: TitleRole::Extra };
        assert_eq!(serde_json::to_value(&entry).unwrap(), json!({"title": 2, "role": "extra"}));
        assert_eq!(serde_json::from_value::<TitleOverrideEntry>(json!({"title": 2, "role": "extra"})).unwrap(), entry);
    }

    #[test]
    fn an_ignored_title_is_never_an_extra() {
        let (disc, settings) = (film_with_extras(), keeping_extras());
        let answers = title_roles(&[(1, TitleRole::Feature), (2, TitleRole::Ignored), (5, TitleRole::Ignored)]);
        let anew = plan_under(&disc, &settings, LookupInputs::default(), Some(&answers), None);
        assert_eq!(roles_of(&anew), vec![(1, feature(None)), (3, nameless())]);
        let first = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        let again = plan_under(&disc, &settings, LookupInputs::default(), Some(&answers), Some(&first));
        assert_eq!(roles_of(&again), vec![(1, feature(None)), (2, PlannedRole::NotWanted), (3, nameless())]);
    }

    #[test]
    fn a_title_not_named_is_an_error_while_extras_are_left_out() {
        let (disc, library) = (two_rival_cuts(), LibraryFacts::default());
        let answers = title_roles(&[(1, TitleRole::Feature)]);
        // With the extras kept too, when the titles were ripped one by one: each was on the sheet.
        for (extras, mode) in [
            (KeepOrLeave::LeaveOut, Mode::Direct),
            (KeepOrLeave::LeaveOut, Mode::Copy),
            (KeepOrLeave::Keep, Mode::Direct),
        ] {
            let settings = answered_extras(extras);
            let first = Plan { mode, ..plan_under(&disc, &settings, LookupInputs::default(), None, None) };
            let again = PlanInputs {
                overrides: Some(&answers),
                earlier: Some(&first),
                ..inputs(&disc, LookupInputs::default(), &settings, &library)
            };
            let refused = "the owner's Assign titles does not name title 2 (t01-00002)";
            assert_eq!(plan(&again), Err(refused.to_string()), "{extras:?} {mode:?}");
        }
    }

    #[test]
    fn the_extras_get_their_names_back_with_the_right_film() {
        let (disc, settings, record) = (film_with_extras(), keeping_extras(), extras_database());
        let answered = |id: i64, earlier: &Plan| {
            let answers = Overrides { identity: Some(movie_id(id)), ..Overrides::default() };
            plan_under(&disc, &settings, known(&record), Some(&answers), Some(earlier))
        };
        let first = plan_under(&disc, &settings, known(&record), None, None);
        let wrong = answered(777, &first);
        let nameless_ones = [extra(ExtraKind::Featurette, None), extra(ExtraKind::Trailer, None)];
        assert_eq!(wrong.extras().map(|title| title.role.clone()).collect::<Vec<_>>(), nameless_ones);
        let right = answered(501, &wrong);
        assert_eq!(right.titles, first.titles);
        assert_eq!(answered(501, &right), right);
        // TheDiscDB answered only after the first plan.
        let before = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        assert_eq!(roles_of(&before), vec![(1, feature(None)), (2, nameless()), (3, nameless())]);
        assert_eq!(answered(501, &before).titles, first.titles);
    }

    #[test]
    fn the_note_of_the_loops_follows_a_plan_made_again() {
        let (disc, settings) = (film_with_extras(), keeping_extras());
        let again = |earlier: &Plan, answers: &Overrides| {
            let plan = plan_under(&disc, &settings, LookupInputs::default(), Some(answers), Some(earlier));
            assert_eq!(plan_under(&disc, &settings, LookupInputs::default(), Some(answers), Some(&plan)), plan);
            plan
        };
        let said = |plan: &Plan| -> Vec<String> {
            let loops = plan.notes.iter().filter(|noted| noted.note == Note::ExtraLeftOut);
            loops.map(|noted| noted.detail.clone()).collect()
        };
        let both = "titles 5 and 9 are no extras: no sound, or one clip repeated";
        let one = "title 9 is no extra: no sound, or one clip repeated";
        // A copy whose first plan had no title has no note yet.
        let first = plan_under(&disc, &settings, LookupInputs::default(), None, None);
        let no_title = Plan { mode: Mode::Copy, titles: vec![], notes: vec![], ..first.clone() };
        let offered = offering(&no_title, &disc, &[1, 2, 3, 5, 9], false);
        let film = title_roles(&[(1, TitleRole::Feature)]);
        assert_eq!(said(&again(&offered, &film)), vec![both]);
        // The user calls title 5 an extra. A later answer that names no title changes nothing about it.
        let with_an_extra = title_roles(&[(1, TitleRole::Feature), (5, TitleRole::Extra)]);
        let named = again(&offered, &with_an_extra);
        assert_eq!(said(&named), vec![one]);
        let identity = Overrides { identity: Some(movie_id(501)), ..Overrides::default() };
        assert_eq!(said(&again(&named, &identity)), vec![one]);
        // The first plan's own note goes, and its other notes stay.
        let other = Noted { note: Note::TitleLeftOut, stream: None, detail: "why".to_string() };
        let mut noted = offering(&Plan { mode: Mode::Copy, titles: vec![], ..first }, &disc, &[1, 2, 3, 5, 9], false);
        noted.notes.push(other.clone());
        assert_eq!(said(&noted), vec![both]);
        let named = again(&noted, &with_an_extra);
        assert_eq!(said(&named), vec![one]);
        assert!(named.notes.contains(&other), "{:?}", named.notes);
    }

    #[test]
    fn a_second_rip_of_a_film_finds_its_extras_again() {
        use crate::decision::{remember, Made};
        use crate::remembered::By;
        let (disc, record) = (film_with_extras(), extras_database());
        // The file was made while the extras were left out. It never holds one, so it is whole all the same.
        for extras in [KeepOrLeave::Keep, KeepOrLeave::LeaveOut] {
            let earlier = answered_extras(extras);
            let first = plan_under(&disc, &earlier, known(&record), None, None);
            let made = Made { keep: earlier.keep.as_ref(), ..Made::default() };
            let file = remember("FP", &disc, &first, &[], &Overrides::default(), &made).unwrap();
            assert_eq!((file.by, file.titles.len()), (Some(By::Rules), 1), "{extras:?}");

            let (settings, library) = (keeping_extras(), LibraryFacts::default());
            let mut second = inputs(&disc, known(&record), &settings, &library);
            second.remembered = Some(&file);
            let plan = run(&second);
            assert_eq!(plan.identity.step, IdentityStep::Remembered);
            let expected = vec![
                (1, feature(None)),
                (2, extra(ExtraKind::Featurette, Some("Making the Film"))),
                (3, extra(ExtraKind::Trailer, Some("Teaser"))),
            ];
            assert_eq!(roles_of(&plan), expected, "{extras:?}");
            assert_eq!(plan.titles.iter().map(|title| title.remembered).collect::<Vec<_>>(), [true, false, false]);
            assert!(plan.notes.iter().any(|noted| noted.note == Note::ExtraLeftOut), "{:?}", plan.notes);
        }
    }

    /// The same when TheDiscDB's entry has no TMDb ID (KP6-E22): the same extra has the same name, so it is filed once.
    #[test]
    fn a_second_rip_finds_the_names_of_an_entry_without_a_tmdb_id_again() {
        use crate::decision::{remember, Made};
        let (disc, record, settings) = (film_with_extras(), entry_without_an_id(), keeping_extras());
        let film = film_called(501, "Made Up Film");
        let page = search_json(&[("movie", 501, "Made Up Film", "Made Up Film", "2001-02-03")]);
        let search = parse_search(&page, "search").unwrap();
        let lookups = || LookupInputs { search: Some(&search), record: Some(&film), ..known(&record) };
        let first = plan_under(&disc, &settings, lookups(), None, None);
        assert_eq!((first.identity.tmdb, roles_of(&first)), (Some(movie_id(501)), entry_roles(true)));
        let made = Made { keep: settings.keep.as_ref(), ..Made::default() };
        let file = remember("FP", &disc, &first, &[], &Overrides::default(), &made).unwrap();
        let library = LibraryFacts::default();
        let mut second = inputs(&disc, lookups(), &settings, &library);
        second.remembered = Some(&file);
        let plan = run(&second);
        assert_eq!(plan.identity.step, IdentityStep::Remembered);
        assert_eq!(roles_of(&plan), entry_roles(true));
    }

    #[test]
    fn a_second_rip_of_a_show_finds_its_extras_again() {
        let disc = made_disc(
            false,
            "MADE_UP_S1_D1",
            &[
                made(1, "0:44:00", "5", "00001.mpls", "1", "8000000000", "", ENG),
                made(2, "0:44:10", "5", "00002.mpls", "2", "8000000000", "", ENG),
                made(3, "0:44:20", "5", "00003.mpls", "3", "8000000000", "", ENG),
                made(4, "0:10:00", "4", "00004.mpls", "4", "1000000000", "", ENG),
                made(5, "2:12:30", "15", "00005.mpls", "1,2,3", "24000000000", "", ENG),
            ],
        );
        let of_episode = |number: u32, seconds: u32| {
            let role = TitleRole::Episodes { season: 1, episodes: vec![number] };
            remembered_title(&format!("{number:05}.mpls"), &number.to_string(), seconds, role)
        };
        let titles = vec![of_episode(1, 2640), of_episode(2, 2650), of_episode(3, 2660)];
        let file = Remembered { tmdb: show_id(99), ..remembered_film(titles) };
        let (settings, library) = (keeping_extras(), LibraryFacts::default());
        let mut second = inputs(&disc, LookupInputs::default(), &settings, &library);
        second.remembered = Some(&file);
        let plan = run(&second);
        let of = |number: u32| (number, episode(Some(1), &[number], None));
        assert_eq!(roles_of(&plan), vec![of(1), of(2), of(3), (4, nameless())]);
        assert_eq!(plan.titles.iter().map(|title| title.remembered).collect::<Vec<_>>(), [true, true, true, false]);
        let why = "title 5 is no extra: it is a play-all";
        assert!(plan.evidence.sentences.iter().any(|sentence| sentence == why), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn episodes_that_a_review_assigned_tell_the_play_all_from_the_extras() {
        // On a DVD the length of all episodes together tells it, so the assigned ones must count as numbered.
        let disc = show_on_a_dvd();
        let of = |number: u32| TitleRole::Episodes { season: 1, episodes: vec![number] };
        let answers = title_roles(&[(8, of(1)), (9, of(2)), (10, of(3))]);
        let plan = plan_under(&disc, &keeping_extras(), LookupInputs::default(), Some(&answers), None);
        let planned = |title: u32, number: u32| (title, episode(Some(1), &[number], None));
        let expected = vec![planned(8, 1), planned(9, 2), planned(10, 3), (7, nameless()), (11, nameless())];
        assert_eq!(roles_of(&plan), expected);
        let why = "title 6 is no extra: it plays all episodes";
        assert!(plan.evidence.sentences.iter().any(|sentence| sentence == why), "{:?}", plan.evidence.sentences);
    }

    #[test]
    fn a_title_with_a_smaller_picture_is_suggested_as_an_extra() {
        let rows = [(1, "0:35:00", "720x480"), (2, "0:42:00", "1920x1080"), (3, "0:42:10", "1920x1080")];
        let rows = [rows.as_slice(), &[(4, "0:42:20", "1920x1080"), (5, "0:10:00", "720x480")]].concat();
        let files: Vec<(String, String)> =
            rows.iter().map(|(number, _, _)| (format!("{number:05}.mpls"), number.to_string())).collect();
        let attrs: Vec<[(u32, &str); 5]> = rows
            .iter()
            .zip(&files)
            .map(|((_, length, _), (file, map))| {
                [(8, "4"), (9, *length), (11, "8000000000"), (16, file.as_str()), (26, map.as_str())]
            })
            .collect();
        let videos: Vec<[(u32, &str); 2]> = rows.iter().map(|(_, _, size)| [(1, "Video"), (19, *size)]).collect();
        let streams: Vec<[(u32, &[(u32, &str)]); 2]> =
            videos.iter().map(|video| [(0, video.as_slice()), (1, ENG_AC3)]).collect();
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = rows
            .iter()
            .zip(attrs.iter().zip(&streams))
            .map(|((number, _, _), (attrs, streams))| (*number, attrs.as_slice(), streams.as_slice()))
            .collect();
        let disc = disc_of(&scan_text(&[(1, "Blu-ray disc")], &titles));
        let answers = Overrides { identity: Some(show_id(99)), season: Some(1), ..Overrides::default() };
        for (extras, word) in [(KeepOrLeave::Keep, "an extra"), (KeepOrLeave::LeaveOut, "not wanted")] {
            let plan = plan_under(&disc, &answered_extras(extras), LookupInputs::default(), Some(&answers), None);
            let said = format!("title 1 suggested as {word}: smaller picture than the other titles");
            assert!(plan.evidence.sentences.contains(&said), "{said}: {:?}", plan.evidence.sentences);
            // The review asks for it, so it is no extra yet.
            let main: BTreeMap<u32, PlannedRole> =
                plan.main_titles().map(|title| (title.title, title.role.clone())).collect();
            let expected: [(u32, &[u32]); 4] = [(1, &[]), (2, &[1]), (3, &[2]), (4, &[3])];
            assert_eq!(main, expected.map(|(title, numbers)| (title, episode(Some(1), numbers, None))).into());
            let extras_planned: Vec<u32> = plan.extras().map(|title| title.title).collect();
            assert_eq!(extras_planned, if extras == KeepOrLeave::Keep { vec![5] } else { vec![] });
        }
    }
}
