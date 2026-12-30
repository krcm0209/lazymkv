//! Spec 8.1's lookups, `core::lookup`. Task 3 holds the answers: TheDiscDB's in `discdb` (spec 8.1, last bullet), with
//! the match of database titles to scan titles (spec 8.3, first paragraph), and TMDb's in `tmdb` (spec 8.1: the search,
//! the record with its external IDs, a season, the recording's slim `tmdb.json`). This file holds `Kind`, the disc kind
//! of spec 8.2, here because 8.1's identification and runtime checks are aware of it, and the two private helpers every
//! parser shares. Task 4 adds `name` (the disc's own name) and the identification of spec 8.1. No I/O: every parser
//! takes the answer's text and a name to show in its errors. Used by Tasks 4 to 7, 11, 13 and 15.

pub mod discdb;
pub mod tmdb;
pub mod stale;
/// The disc's own name: spec 8.1's parsing, cleaning, generic names and plausibility, and 8.2's season marker (Task 4).
pub mod name;

use std::str::FromStr;

/// The disc kind of spec 8.2 (TheDiscDB's "Movie" or "Series", or the structural decision); defined here because 8.1's
/// identification and runtime checks are kind-aware; `plan::kind` re-exports it. Spec 8.2. Def: T3. Use: T4 to T7,
/// T11, T13, T15.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Movie,
    Tv,
}

impl Kind {
    /// Both kinds in spec 8.2's order: a movie (the default), then TV.
    pub const ALL: [Kind; 2] = [Kind::Movie, Kind::Tv];

    /// "movie" or "tv", the serde spelling. Spec 8.2.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Movie => "movie",
            Kind::Tv => "tv",
        }
    }
}

/// "movie" or "tv" exactly; any other text is refused with a sentence naming it. Spec 8.2.
impl FromStr for Kind {
    type Err = String;

    fn from_str(text: &str) -> Result<Kind, String> {
        Kind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| format!("{text:?} is not a disc kind (movie or tv)"))
    }
}

/// Movie to Movie, Tv to Tv (the two enums name the same two kinds; `TmdbKind` is TMDb's numbering space). Spec 8.1.
/// Def: T3. Use: T4, T7, T13.
impl From<tmdb::TmdbKind> for Kind {
    fn from(kind: tmdb::TmdbKind) -> Kind {
        match kind {
            tmdb::TmdbKind::Movie => Kind::Movie,
            tmdb::TmdbKind::Tv => Kind::Tv,
        }
    }
}

/// Movie to Movie, Tv to Tv: the TMDb kind a disc of this kind is searched and paired as. Spec 8.1. Def: T3. Use: T4,
/// T7, T13.
impl From<Kind> for tmdb::TmdbKind {
    fn from(kind: Kind) -> tmdb::TmdbKind {
        match kind {
            Kind::Movie => tmdb::TmdbKind::Movie,
            Kind::Tv => tmdb::TmdbKind::Tv,
        }
    }
}

/// An answer's text without the one byte-order mark a Windows recorder may write before it (the recorder's PowerShell
/// jobs write UTF-8 with one, as `recording::read_json` allows for).
fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// An answer's JSON (after `without_bom`) as `T`; Err is serde_json's message after `shown` and ": ".
fn parse_json<T: serde::de::DeserializeOwned>(text: &str, shown: &str) -> Result<T, String> {
    serde_json::from_str(without_bom(text)).map_err(|error| format!("{shown}: {error}"))
}

// Spec 8.1's identification (Task 4). These items add no `use` line to this file: they name
// `crate::settings::Settings`, `crate::review::ReviewReason` and the child modules `discdb`, `tmdb` and `name` by
// path, so they never clash with the imports Task 3 wrote above.

/// Spec 8.1's table rows, after the owner's review: Reviewed is spec 11's Set identity (8.8 "A review decision sets the
/// confidences it covers to 1.00"). Def: T4. Use: T7, T13, T15.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityStep {
    /// Spec 11's Set identity: the owner chose the identity (1.00, 8.8).
    Reviewed,
    /// Step 1: a remembered decision for this fingerprint (1.00).
    Remembered,
    /// Step 2: TheDiscDB match on both the disc ID and the fingerprint (0.99).
    DiscdbBoth,
    /// Step 3: TheDiscDB match on one of them (0.95).
    DiscdbOne,
    /// Step 4: TMDb search on the disc's own name, exactly one plausible result, or several of which exactly one is of
    /// the disc's structural kind (8.2) and every other is of the other kind, and the runtime check passes (0.90, or
    /// 0.84 with identity_ambiguous when tmdb_only_autofile is off; 8.1 row 4 as amended by the owner's ruling A2 of
    /// 2026-11-23, pull request 7's notes).
    TmdbOne,
    /// Step 5: TMDb search with several plausible results that row 4 does not cover, a failed or impossible runtime
    /// check, a result that only the name without its edition and part marks finds, or a film on disc 2 or higher
    /// (0.50, identity_ambiguous; 8.1 row 5 as amended by the owner's ruling A2 of 2026-11-23, pull request 7's notes,
    /// and twice on 2026-12-29, `found_by_name` and `search_by_name`).
    TmdbSeveral,
    /// Step 6: nothing (0, identity_unknown).
    Nothing,
}

impl IdentityStep {
    /// The serde spelling (snake_case of the variant). Spec 8.1.
    pub fn as_str(self) -> &'static str {
        match self {
            IdentityStep::Reviewed => "reviewed",
            IdentityStep::Remembered => "remembered",
            IdentityStep::DiscdbBoth => "discdb_both",
            IdentityStep::DiscdbOne => "discdb_one",
            IdentityStep::TmdbOne => "tmdb_one",
            IdentityStep::TmdbSeveral => "tmdb_several",
            IdentityStep::Nothing => "nothing",
        }
    }

    /// Every step, in the order `identify` tries them. Spec 8.1.
    pub const ALL: [IdentityStep; 7] = [
        IdentityStep::Reviewed,
        IdentityStep::Remembered,
        IdentityStep::DiscdbBoth,
        IdentityStep::DiscdbOne,
        IdentityStep::TmdbOne,
        IdentityStep::TmdbSeveral,
        IdentityStep::Nothing,
    ];
}

impl std::str::FromStr for IdentityStep {
    type Err = String;

    /// Only the `as_str` spellings.
    fn from_str(text: &str) -> Result<IdentityStep, String> {
        IdentityStep::ALL
            .into_iter()
            .find(|step| step.as_str() == text)
            .ok_or_else(|| format!("'{text}' is not an identity step"))
    }
}

/// Step 1, and a review decision (8.8): 1.00. Def: T4. Use: T4, T7, T8, T10, T13.
pub const REMEMBERED_CONFIDENCE: f64 = 1.00;
/// Step 2. Def: T4. Use: T4.
pub const DISCDB_BOTH_CONFIDENCE: f64 = 0.99;
/// Step 3. Def: T4. Use: T4.
pub const DISCDB_ONE_CONFIDENCE: f64 = 0.95;
/// Step 4. Def: T4. Use: T4.
pub const TMDB_ONE_CONFIDENCE: f64 = 0.90;
/// Step 4 "When `tmdb_only_autofile` is off, step 4 is capped at 0.84 and adds `identity_ambiguous`". Def: T4. Use: T4.
pub const TMDB_ONE_CAPPED_CONFIDENCE: f64 = 0.84;
/// Step 5. Def: T4. Use: T4.
pub const TMDB_SEVERAL_CONFIDENCE: f64 = 0.50;
/// Step 6. Def: T4. Use: T4.
pub const NOTHING_CONFIDENCE: f64 = 0.0;

/// (confidence, review reason) of a step: Reviewed and Remembered 1.00; reads settings.tmdb_only_autofile for TmdbOne
/// (0.84 and IdentityAmbiguous when off); TmdbSeveral gives IdentityAmbiguous, Nothing gives IdentityUnknown. Spec 8.1
/// table, 8.8. Reads only `tmdb_only_autofile`. Def: T4. Use: T4, T7.
pub fn identity_confidence(
    step: IdentityStep,
    settings: &crate::settings::Settings,
) -> (f64, Option<crate::review::ReviewReason>) {
    use crate::review::ReviewReason;
    match step {
        IdentityStep::Reviewed | IdentityStep::Remembered => (REMEMBERED_CONFIDENCE, None),
        IdentityStep::DiscdbBoth => (DISCDB_BOTH_CONFIDENCE, None),
        IdentityStep::DiscdbOne => (DISCDB_ONE_CONFIDENCE, None),
        IdentityStep::TmdbOne if settings.tmdb_only_autofile => (TMDB_ONE_CONFIDENCE, None),
        IdentityStep::TmdbOne => (TMDB_ONE_CAPPED_CONFIDENCE, Some(ReviewReason::IdentityAmbiguous)),
        IdentityStep::TmdbSeveral => (TMDB_SEVERAL_CONFIDENCE, Some(ReviewReason::IdentityAmbiguous)),
        IdentityStep::Nothing => (NOTHING_CONFIDENCE, Some(ReviewReason::IdentityUnknown)),
    }
}

/// What the runtime checks compare against (8.1 "Runtime check"): the planned features' or cuts' durations (8.3, 8.4),
/// the longest rival when none is planned, and the durations of the disc's episode-length groups (8.2). The planner
/// fills it from the structural pass before the TMDb match (6.1 step 5's order). Def: T4. Use: T4, T7.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RuntimeFacts {
    /// The planned features or cuts, seconds, in plan order, then the shorter versions that an answer leaves out (the
    /// what-to-keep design, part 9.6).
    pub feature_seconds: Vec<u32>,
    /// The longest rival, seconds, for a movie with no planned feature.
    pub longest_rival_seconds: Option<u32>,
    /// The episode-length groups (`plan::kind::episode_length_groups`), seconds, in group order.
    pub episode_group_seconds: Vec<u32>,
}

/// Spec 8.1 "within 3% of the TMDb runtime": a fixed value (spec 14), not a setting. Def: T4. Use: T4.
pub const MOVIE_RUNTIME_TOLERANCE: f64 = 0.03;
/// Spec 8.1 "within 15% of the median duration of the disc's episode-length groups": a fixed value. Def: T4. Use: T4.
pub const TV_RUNTIME_TOLERANCE: f64 = 0.15;

/// Movies: at least one of `feature_seconds` (else `longest_rival_seconds`) within 3% of `runtime_min * 60`; false
/// without a runtime or without any duration. Spec 8.1 "Runtime check for movies". Def: T4. Use: T4.
pub fn movie_runtime_ok(facts: &RuntimeFacts, runtime_min: Option<u32>) -> bool {
    let Some(minutes) = runtime_min else {
        return false;
    };
    let target = f64::from(minutes) * 60.0;
    let durations: Vec<u32> = if facts.feature_seconds.is_empty() {
        facts.longest_rival_seconds.into_iter().collect()
    } else {
        facts.feature_seconds.clone()
    };
    durations.iter().any(|&seconds| within(f64::from(seconds), target, MOVIE_RUNTIME_TOLERANCE))
}

/// TV: the median of `episode_runtimes_min` within 15% of the median of `episode_group_seconds / 60`; false when
/// either list is empty. The median of an even count is the mean of the two middle values. Spec 8.1 "For TV". Def: T4.
/// Use: T4.
pub fn tv_runtime_ok(facts: &RuntimeFacts, episode_runtimes_min: &[u32]) -> bool {
    let tmdb: Vec<f64> = episode_runtimes_min.iter().map(|&minutes| f64::from(minutes)).collect();
    let disc: Vec<f64> = facts.episode_group_seconds.iter().map(|&seconds| f64::from(seconds) / 60.0).collect();
    match (median_of(&tmdb), median_of(&disc)) {
        (Some(tmdb_median), Some(disc_median)) => within(tmdb_median, disc_median, TV_RUNTIME_TOLERANCE),
        _ => false,
    }
}

/// |a - b| <= tolerance * b. Spec 8.1's "within N% of" (b is the figure the percentage is of). Def: T4. Use: T4, T5
/// (rule 4's 10%), T6 (suggest_by_runtime's 15%).
pub fn within(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance * b
}

/// The median of `values`: the middle value of an odd count, the mean of the two middle values of an even count; None
/// for none. A separate copy on purpose: `audio::measures::py_median` is the Python-exact rule of the ported module
/// (RP6, RP20) and private to it, and `lazymkv-dev`'s `ocr_compare::median` lives in a crate core cannot call.
fn median_of(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let count = sorted.len();
    if count == 0 {
        None
    } else if count % 2 == 1 {
        Some(sorted[count / 2])
    } else {
        Some((sorted[count / 2 - 1] + sorted[count / 2]) / 2.0)
    }
}

/// A TheDiscDB description's meaning (8.1 last bullet, D14, 8.7 "the one TheDiscDB describes as subtitles or SDH"):
/// "comment" gives Commentary; "audio desc", "descriptive", "DVS", "visually impaired" give AudioDescription; "SDH",
/// "hearing" give Sdh; "isolated score", "score only" give IsolatedScore; "music and effects", "music & effects", "M&E"
/// give MusicAndEffects; "subtitle" (unless the text also names commentary: "Commentary subtitles" is Commentary only,
/// since a commentary description is not a plain one), or a description that after trimming and case-folding equals
/// the track's own `language` (TheDiscDB's language name: "English"; Knowing's "ENglish" included), gives Dialogue. All
/// case-insensitive, substring matches, in this order; a text can carry several. IsolatedScore, MusicAndEffects and
/// Dialogue are provisional: TheDiscDB's wording for them is not yet known (8.1's last bullet names no such word; every
/// subtitle description in the 18 answers and the pinned files is a bare language name). Def: T4. Use: T8, T9, T10.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DescriptionKind {
    Commentary,
    AudioDescription,
    Sdh,
    IsolatedScore,
    MusicAndEffects,
    Dialogue,
}

impl DescriptionKind {
    /// The serde spelling (snake_case of the variant). Spec 8.1.
    pub fn as_str(self) -> &'static str {
        match self {
            DescriptionKind::Commentary => "commentary",
            DescriptionKind::AudioDescription => "audio_description",
            DescriptionKind::Sdh => "sdh",
            DescriptionKind::IsolatedScore => "isolated_score",
            DescriptionKind::MusicAndEffects => "music_and_effects",
            DescriptionKind::Dialogue => "dialogue",
        }
    }

    /// Every kind, in the order `description_kinds` tests them. Spec 8.1.
    pub const ALL: [DescriptionKind; 6] = [
        DescriptionKind::Commentary,
        DescriptionKind::AudioDescription,
        DescriptionKind::Sdh,
        DescriptionKind::IsolatedScore,
        DescriptionKind::MusicAndEffects,
        DescriptionKind::Dialogue,
    ];
}

impl std::str::FromStr for DescriptionKind {
    type Err = String;

    /// Only the `as_str` spellings.
    fn from_str(text: &str) -> Result<DescriptionKind, String> {
        DescriptionKind::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| format!("'{text}' is not a description kind"))
    }
}

/// The phrases of each description kind, lower-case (spec 8.1 last bullet and D14; see DescriptionKind).
const COMMENTARY_PHRASES: [&str; 1] = ["comment"];
const AUDIO_DESCRIPTION_PHRASES: [&str; 4] = ["audio desc", "descriptive", "dvs", "visually impaired"];
const SDH_PHRASES: [&str; 2] = ["sdh", "hearing"];
const ISOLATED_SCORE_PHRASES: [&str; 2] = ["isolated score", "score only"];
const MUSIC_AND_EFFECTS_PHRASES: [&str; 3] = ["music and effects", "music & effects", "m&e"];
const DIALOGUE_PHRASES: [&str; 1] = ["subtitle"];

/// True when `text` contains one of `phrases`.
fn mentions(text: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| text.contains(*phrase))
}

/// The kinds `text` names, in DescriptionKind's order, each once; `language` is the track's own TheDiscDB `language`
/// ("English"), which a bare-language description equals. "subtitle" gives Dialogue unless the text also names
/// commentary (Open point 29: a plain subtitle description is Dialogue, and a commentary description is not plain;
/// 8.1's last bullet). Spec 8.1 last bullet, D14, 8.7. Def: T4. Use: T8, T9, T10.
pub fn description_kinds(text: &str, language: Option<&str>) -> Vec<DescriptionKind> {
    let folded = text.trim().to_lowercase();
    let own_language = language.map(|language| language.trim().to_lowercase()).filter(|language| !language.is_empty());
    let mut kinds = Vec::new();
    if mentions(&folded, &COMMENTARY_PHRASES) {
        kinds.push(DescriptionKind::Commentary);
    }
    if mentions(&folded, &AUDIO_DESCRIPTION_PHRASES) {
        kinds.push(DescriptionKind::AudioDescription);
    }
    if mentions(&folded, &SDH_PHRASES) {
        kinds.push(DescriptionKind::Sdh);
    }
    if mentions(&folded, &ISOLATED_SCORE_PHRASES) {
        kinds.push(DescriptionKind::IsolatedScore);
    }
    if mentions(&folded, &MUSIC_AND_EFFECTS_PHRASES) {
        kinds.push(DescriptionKind::MusicAndEffects);
    }
    let plain_subtitle = mentions(&folded, &DIALOGUE_PHRASES) && !kinds.contains(&DescriptionKind::Commentary);
    if plain_subtitle || own_language.as_deref() == Some(folded.as_str()) {
        kinds.push(DescriptionKind::Dialogue);
    }
    kinds
}

/// What the lookups gave (recorded, synthetic, or live in phase 2). `pending` flags say the answer is not in yet (8.1
/// "the lookup is recorded as pending"). Def: T4. Use: T7, T15.
#[derive(Clone, Debug, Default)]
pub struct LookupInputs<'a> {
    /// The disc's own name, built by the caller with `name::disc_name` (a generic name is signalled by
    /// `DiscName.generic`, not by None).
    pub name: Option<&'a name::DiscName>,
    /// `/api/discid/{id}`: the first record of the array that has titles, or None (a miss, or no disc ID: a DVD).
    pub discdb_by_disc_id: Option<&'a discdb::DiscDbRecord>,
    /// `/api/dischash/{hash}`.
    pub discdb_by_fingerprint: Option<&'a discdb::DiscDbRecord>,
    pub discdb_pending: bool,
    /// The search 8.1 runs on the cleaned name (or on TheDiscDB's title and year when the entry has no TMDb ID). When
    /// the disc name's `tagged` differs from its `cleaned` once both are folded (`name::fold_name`), the caller searches
    /// TMDb with both names and passes the two answer pages merged in order, the cleaned name's results first and then
    /// the tagged name's results not already among them, so the tagged match can be found (H1) and `PIRANHA_3D` keeps its
    /// fallback to Piranha. Spec 8.1, ruling J8.
    pub search: Option<&'a tmdb::TmdbSearch>,
    /// The record fetched for the identity in hand.
    pub record: Option<&'a tmdb::TmdbRecord>,
    pub tmdb_pending: bool,
    /// Step 1: the TMDb identity of a remembered decision for this fingerprint (`Remembered.tmdb`); plan::plan fills it
    /// from PlanInputs.remembered.
    pub remembered: Option<tmdb::TmdbIdentity>,
    /// The owner's Set identity (spec 11), before step 1; plan::plan fills it from PlanInputs.overrides.
    pub reviewed: Option<tmdb::TmdbIdentity>,
    /// The record of the kind's TMDb match (phase 4 design part 10, source 3) of a plan to follow, as a replay is
    /// told it (`--planned`, T44-R15 as amended by T44-E2, Z4-33): `kind_match` then follows it instead of deciding
    /// afresh, so the replay gives the kind the plan had whatever answers arrived or failed since. None: no plan to
    /// follow. `plan::plan` puts an earlier plan's record here. Def: phase 4 pull request 4.
    pub kind_match_record: Option<KindMatchRecord>,
}

/// What a plan's pass did with the kind's TMDb match, as the plan records it (`PlanEvidence.kind_lookup_pending` and
/// `kind_match_fit`; T44-E2): the match could not be read (a lookup was pending), it was read and fit (the pass took
/// its kind from it), or neither. Def: phase 4 pull request 4. Use: `kind_match`, `plan::plan`, `lazymkv-dev plan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindMatchRecord {
    Pending,
    Fit,
    No,
}

/// The evidence sentence of a plan whose kind's TMDb match could not be read (T44-R12, Z4-33). Def: phase 4 pull
/// request 4. Use: `kind_match`, `plan::plan`.
pub const KIND_LOOKUP_PENDING: &str =
    "the kind's TMDb match could not be read: a lookup was pending when the plan was made (phase 4 design, part 10)";

/// What the kind's TMDb match gives (phase 4 design part 10, source 3). Def: phase 4 pull request 4. Use: `plan::plan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindMatch {
    /// The one plausible result fits the disc: the disc's kind is its kind.
    Fits(tmdb::TmdbKind),
    /// No TheDiscDB record is in hand and a lookup is pending, or the record followed is `Pending`: it could not be
    /// read.
    Pending,
    /// The match gives no kind.
    No,
}

/// Phase 4 design part 10's source 3, the kind's TMDb match (T44-R10, R11, R12, as amended by T44-E2). With a record
/// to follow (`inputs.kind_match_record`): `Pending` gives `Pending` with the sentence `KIND_LOOKUP_PENDING`; `No`
/// gives `No`; `Fit` reads the match as below with the pending check left out (the inputs' pending flags are ignored).
/// With none: `Pending`, with the sentence, when no TheDiscDB record is in hand and a lookup is pending
/// (`discdb_pending` or `tmdb_pending`). `Fits` with the result's kind when TheDiscDB answered and has no
/// record, the disc's name is not generic, its search leaves exactly one plausible result (`plausible_by_name`, ruling
/// H1's tagged name included), that result's record is in hand and it fits: a film when one of `group_seconds` (every
/// candidate group) is within 3% of the record's running time (`movie_runtime_ok`), a show when `tv_runtime_ok` passes
/// over `episode_seconds` (the episode-length groups that are no play-all) against the record's episode running times
/// for the season in the disc's name, or the whole show's when it has none. `No` otherwise, also when a TheDiscDB
/// record is in hand or only the name without its edition and part marks finds the result (`found_by_name`). It writes
/// no other evidence: the plan names the source in its kind sentence. Not called with an owner's kind. Pure. Def:
/// phase 4 pull request 4. Use: `plan::plan`.
pub fn kind_match(
    inputs: &LookupInputs<'_>,
    group_seconds: &[u32],
    episode_seconds: &[u32],
    evidence: &mut Vec<String>,
) -> KindMatch {
    let in_hand = inputs.discdb_by_disc_id.is_some() || inputs.discdb_by_fingerprint.is_some();
    let pending = match inputs.kind_match_record {
        Some(KindMatchRecord::No) => return KindMatch::No,
        Some(KindMatchRecord::Pending) => true,
        Some(KindMatchRecord::Fit) => false,
        None => !in_hand && (inputs.discdb_pending || inputs.tmdb_pending),
    };
    if pending {
        evidence.push(KIND_LOOKUP_PENDING.to_string());
        return KindMatch::Pending;
    }
    if in_hand {
        return KindMatch::No;
    }
    let Some(disc_name) = inputs.name.filter(|disc_name| !disc_name.generic) else { return KindMatch::No };
    let Some(search) = inputs.search else { return KindMatch::No };
    let [(identity, _)] = plausible_by_name(search, disc_name, &mut Vec::new())[..] else { return KindMatch::No };
    let Some(record) = inputs.record.filter(|record| record.identity == identity) else { return KindMatch::No };
    let fits = match identity.kind {
        tmdb::TmdbKind::Movie => {
            let groups = RuntimeFacts { feature_seconds: group_seconds.to_vec(), ..RuntimeFacts::default() };
            movie_runtime_ok(&groups, record.runtime)
        }
        tmdb::TmdbKind::Tv => {
            let episodes = RuntimeFacts { episode_group_seconds: episode_seconds.to_vec(), ..RuntimeFacts::default() };
            tv_runtime_ok(&episodes, &record.episode_runtimes(disc_name.season))
        }
    };
    if fits {
        KindMatch::Fits(identity.kind)
    } else {
        KindMatch::No
    }
}

/// The identity 8.1 fixes at planning time. Def: T4. Use: T7, T11, T13, T15.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Identity {
    pub step: IdentityStep,
    pub confidence: f64,
    pub tmdb: Option<tmdb::TmdbIdentity>,
    /// From the record when fetched, else from TheDiscDB's media, else from the one plausible result.
    pub title: Option<String>,
    pub year: Option<i32>,
    pub original_language: Option<String>,
    pub review: Option<crate::review::ReviewReason>,
    /// The plausible results' identities: every plausible result in steps 4 and 5, so one or several in step 4 (several
    /// when exactly one is of the disc's structural kind, the owner's ruling A2 of 2026-11-23, pull request 7's notes).
    pub plausible: Vec<tmdb::TmdbIdentity>,
    /// Whether a runtime check ran and what it said (None: not applicable, no record, or no runtime).
    pub runtime_check: Option<bool>,
    /// Pending lookups (8.1: planning proceeds on structure alone; the file phase waits in AwaitingLookup).
    pub lookup_pending: bool,
    /// One sentence per piece of evidence, in order ("TheDiscDB knows the fingerprint", "name 'JOHN_WICK_UHD' cleaned to
    /// 'JOHN WICK'").
    pub evidence: Vec<String>,
}

/// Spec 8.1 steps 1 to 6 in order, after the owner's review: `inputs.reviewed` is Some (Reviewed, 1.00, that identity);
/// `inputs.remembered` is Some (Remembered, 1.00, that identity); TheDiscDB by both disc ID and fingerprint (0.99: both
/// records present and their TMDb IDs equal, or one of them lacking an ID) or by one (0.95); else the search on a
/// non-generic cleaned name (where a result matching the name with its region and format tags kept, `DiscName.tagged`,
/// is the only plausible one when there is such a result: spec 8.1, ruling H1): exactly one plausible result, or
/// several of which preferring the structural kind leaves exactly one and every other is of the other kind (the owner's
/// ruling A2 of 2026-11-23, pull request 7's notes), and the runtime check of that result passes (0.90, or 0.84 plus
/// identity_ambiguous when tmdb_only_autofile is off); several plausible results that case does not cover, or a failed
/// or impossible runtime check (0.50, identity_ambiguous); else nothing (0, identity_unknown). The runtime check run is
/// the one for the plausible result's own TmdbKind (movie_runtime_ok for Movie, tv_runtime_ok for Tv), whatever `kind`
/// is ("Movies and TV are searched together"); `kind` (the structural kind) is used only to prefer results of that kind
/// when several are plausible, and so to decide ruling A2's case. A generic name is never searched. A pending lookup
/// does not lower the step reached by the answers in hand; it sets lookup_pending. A TheDiscDB entry without a TMDb ID
/// is searched by its title (`inputs.search` is that search): exactly one plausible result after preferring TheDiscDB's
/// kind and then its year keeps the TheDiscDB step with that result's identity, but one result whose kind or year
/// contradicts TheDiscDB's is step 5 with that identity; several give step 5, none step 6; when neither TheDiscDB
/// record has a TMDb ID the fingerprint's title is searched, unless only the disc ID record has one; an entry with
/// neither a TMDb ID nor a title falls through to the disc name's search. In the disc name's search, preferring the
/// structural kind picks the result shown (`tmdb`, and the runtime check run on it); several plausible results stay
/// step 5 (8.1 row 5) unless that result is the only one of its kind and its runtime check passes (ruling A2: step 4,
/// with one more evidence sentence), and `plausible` lists them all. When no result matches the name, one that matches
/// it without its edition and part marks is step 5, whatever its runtime check gives (`found_by_name`), and a film is
/// step 5 when the disc's name gives disc 2 or higher (`search_by_name`). Reads only `settings.tmdb_only_autofile`.
/// Def: T4. Use: T7.
pub fn identify(
    inputs: &LookupInputs<'_>,
    kind: Kind,
    runtime: &RuntimeFacts,
    settings: &crate::settings::Settings,
) -> Identity {
    let mut evidence = Vec::new();
    if inputs.discdb_pending {
        evidence.push("the TheDiscDB lookup is pending".to_string());
    }
    if inputs.tmdb_pending {
        evidence.push("the TMDb lookup is pending".to_string());
    }
    if let Some(disc_name) = inputs.name {
        evidence.push(format!("name '{}' cleaned to '{}'", disc_name.raw, disc_name.cleaned));
        if let Some(season) = disc_name.season {
            evidence.push(format!("season {season} parsed from the name"));
        }
        if let Some(disc) = disc_name.disc {
            evidence.push(format!("disc {disc} parsed from the name"));
        }
    }
    let found = find_identity(inputs, kind, runtime, &mut evidence);
    let (confidence, review) = identity_confidence(found.step, settings);
    let (title, year, original_language) = describe_identity(found.tmdb, inputs.record, found.media, found.result);
    Identity {
        step: found.step,
        confidence,
        tmdb: found.tmdb,
        title,
        year,
        original_language,
        review,
        plausible: found.plausible,
        runtime_check: found.runtime_check,
        lookup_pending: inputs.discdb_pending || inputs.tmdb_pending,
        evidence,
    }
}

/// The TMDb record spec 8.1's chain fetches next for the answers in `inputs` (design part 8.2 items 3 and 4), by the
/// same rule `identify` applies, so the fetched record and the plan's identity agree except as said below: the owner's
/// reviewed identity, else the remembered one; else the TheDiscDB match's TMDb ID (`discdb_match`); else, for a match
/// without a TMDb ID but with a title, the one result `search_by_entry` keeps after preferring the entry's kind and
/// year, read over `inputs.search`; else, for a non-generic disc name, the one result `found_by_name` leaves, or,
/// of several plausible results, the one show (`TmdbKind::Tv`) when `kind` is TV and every other is a film (T42-R14,
/// design part 7.4), else the one film (`TmdbKind::Movie`) when every other is TV (the owner's ruling A2 of
/// 2026-11-23, pull request 7's notes). None for any other several plausible results, when no search answer is in
/// hand, or for a generic or absent name. `kind` is the plan's kind. The chain gives the kind of the plan in the job's
/// state.json (`crates/clients/src/chain.rs`, `wanted`; its inputs from `crates/engine/src/arrival.rs`,
/// `chain_inputs`). Its first round starts with the scan, before any plan, so it gives None, and a TV disc whose show
/// shares its name with exactly one film first gets the film's record. The planner chooses again with its kind
/// (`plan::plan`, sentence `plan::RECORD_CHOSEN_AGAIN`) and marks the TMDb lookup pending. A later round then has
/// the plan's kind and asks for the show's record. With the kind, equals `identify(..).tmdb` except on a TV disc whose
/// name's search leaves several shows and exactly one film: this gives the film, where `identify` shows none of them.
/// Def: T16, T42-R14. Use: T16, T42-R14 (`plan::plan`, the chain's `wanted`).
pub fn record_to_fetch(inputs: &LookupInputs<'_>, kind: Option<Kind>) -> Option<tmdb::TmdbIdentity> {
    // The same steps as `find_identity`; the evidence is thrown away, and no runtime check runs.
    let mut evidence = Vec::new();
    if let Some(identity) = inputs.reviewed.or(inputs.remembered) {
        return Some(identity);
    }
    if let Some((step, record)) = discdb_match(inputs, &mut evidence) {
        if let Some(identity) = record.tmdb_identity() {
            return Some(identity);
        }
        if let Some((title, year)) = record.title_and_year() {
            return search_by_entry(inputs, step, record, &title, year, &mut evidence).tmdb;
        }
    }
    let disc_name = inputs.name.filter(|disc_name| !disc_name.generic)?;
    let search = inputs.search?;
    let (plausible, _) = found_by_name(search, disc_name, &mut evidence);
    if let [(identity, _)] = plausible.as_slice() {
        return Some(*identity);
    }
    // T42-R14: with the kind TV, the one show among films; else ruling A2's one film among TV entries.
    let only_one_of = |kind: tmdb::TmdbKind| {
        let mut of_kind = plausible.iter().filter(|(identity, _)| identity.kind == kind);
        match (of_kind.next(), of_kind.next()) {
            (Some((identity, _)), None) => Some(*identity),
            _ => None,
        }
    };
    let one_show = only_one_of(tmdb::TmdbKind::Tv);
    if kind == Some(Kind::Tv) && one_show.is_some() {
        return one_show;
    }
    only_one_of(tmdb::TmdbKind::Movie)
}

/// The title of S47's entry-title search (design part 8.2 item 3, spec 8.1; Ruling T4-R5): the trimmed media title of
/// the TheDiscDB record `discdb_match` picks, when that record has a title and no TMDb ID; None when no record is in
/// hand, or the picked one has a TMDb ID or no title. The year is never part of the query (`/search/multi` takes only
/// `query`, S20); `search_by_entry` checks it. Pure. Def: T4-3. Use: T4-3 (chain, restart), T4-8 (`search_queries`).
pub fn entry_search_title(inputs: &LookupInputs<'_>) -> Option<String> {
    let (_, record) = discdb_match(inputs, &mut Vec::new())?;
    if record.tmdb_identity().is_some() {
        return None;
    }
    record.title_and_year().map(|(title, _)| title)
}

/// The TMDb identity TheDiscDB names for the disc: the TMDb ID of the record `discdb_match` picks, whatever identity
/// the owner gave; None when no record is in hand or the picked one has no TMDb ID. Pure. Def: phase 4, finding F16.
/// Use: `plan::plan`, where the map keeps its episode names for this identity only (spec 8.9).
pub(crate) fn discdb_identity(inputs: &LookupInputs<'_>) -> Option<tmdb::TmdbIdentity> {
    discdb_match(inputs, &mut Vec::new())?.1.tmdb_identity()
}

/// Whether the entry of TheDiscDB for the disc is of the film or show `given`: it names it by TMDb's ID, or it has no
/// TMDb ID and its title is that of TMDb's record of `given` (`name::fold_name`, KP6-E22). False without an entry, and
/// for one without an ID while that record is not in hand. Pure. Def: what-to-keep plan 6. Use: the plan, for the names
/// of extras only; a map's episode names go by `discdb_identity`.
pub(crate) fn discdb_entry_is_of(inputs: &LookupInputs<'_>, given: tmdb::TmdbIdentity) -> bool {
    let Some((_, entry)) = discdb_match(inputs, &mut Vec::new()) else { return false };
    if let Some(named) = entry.tmdb_identity() {
        return named == given;
    }
    let title = entry.title_and_year().map(|(title, _)| name::fold_name(&title)).filter(|title| !title.is_empty());
    let in_hand = inputs.record.filter(|record| record.identity == given);
    title.is_some() && title == in_hand.map(|record| name::fold_name(&record.title))
}

/// The queries of a search page (design part 8.2 items 2 and 3, 8.4; J8, S47): the entry title alone when
/// `entry_search_title` names one (Ruling T4-R5); else, for a disc name that is not generic, its cleaned name, then its
/// tagged name when the two differ once folded (`name::fold_name`); else none. Pure. Def: T4-8. Use: T4-9.
pub fn search_queries(inputs: &LookupInputs<'_>) -> Vec<String> {
    if let Some(title) = entry_search_title(inputs) {
        return vec![title];
    }
    let Some(disc_name) = inputs.name.filter(|disc_name| !disc_name.generic) else { return Vec::new() };
    let mut queries = vec![disc_name.cleaned.clone()];
    if disc_name.has_tagged_form() {
        queries.push(disc_name.tagged.clone());
    }
    queries
}

/// The step `identify` reached and what it rests on: the TheDiscDB record whose media may name the work, and the one
/// plausible search result.
struct IdentityFound<'a> {
    step: IdentityStep,
    tmdb: Option<tmdb::TmdbIdentity>,
    media: Option<&'a discdb::DiscDbRecord>,
    result: Option<&'a tmdb::TmdbSearchResult>,
    plausible: Vec<tmdb::TmdbIdentity>,
    runtime_check: Option<bool>,
}

impl<'a> IdentityFound<'a> {
    /// `step` with nothing found yet.
    fn at(step: IdentityStep) -> IdentityFound<'a> {
        IdentityFound { step, tmdb: None, media: None, result: None, plausible: Vec::new(), runtime_check: None }
    }
}

/// "movie 245891", "tv 1437".
fn identity_text(identity: tmdb::TmdbIdentity) -> String {
    format!("{} {}", identity.kind.as_str(), identity.id)
}

/// The identities of `found`, joined by ", ".
fn identity_list(found: &[(tmdb::TmdbIdentity, &tmdb::TmdbSearchResult)]) -> String {
    found.iter().map(|(identity, _)| identity_text(*identity)).collect::<Vec<String>>().join(", ")
}

/// Steps 1 to 6 in order (see `identify`).
fn find_identity<'a>(
    inputs: &LookupInputs<'a>,
    kind: Kind,
    runtime: &RuntimeFacts,
    evidence: &mut Vec<String>,
) -> IdentityFound<'a> {
    if let Some(identity) = inputs.reviewed {
        evidence.push(format!("the owner set the identity to {}", identity_text(identity)));
        return IdentityFound {
            tmdb: Some(identity),
            media: discdb_media_for(inputs, identity),
            ..IdentityFound::at(IdentityStep::Reviewed)
        };
    }
    if let Some(identity) = inputs.remembered {
        evidence.push(format!("a remembered decision names {}", identity_text(identity)));
        return IdentityFound {
            tmdb: Some(identity),
            media: discdb_media_for(inputs, identity),
            ..IdentityFound::at(IdentityStep::Remembered)
        };
    }
    if let Some((step, record)) = discdb_match(inputs, evidence) {
        if let Some(identity) = record.tmdb_identity() {
            evidence.push(format!("TheDiscDB names {}", identity_text(identity)));
            return IdentityFound { tmdb: Some(identity), media: Some(record), ..IdentityFound::at(step) };
        }
        if let Some((title, year)) = record.title_and_year() {
            let with_year = year.map(|year| format!(" and year {year}")).unwrap_or_default();
            evidence.push(format!("TheDiscDB gives no TMDb ID: TMDb is searched with its title '{title}'{with_year}"));
            return search_by_entry(inputs, step, record, &title, year, evidence);
        }
        evidence.push("TheDiscDB gives neither a TMDb ID nor a title".to_string());
    }
    search_by_name(inputs, kind, runtime, evidence)
}

/// A TheDiscDB record in hand whose TMDb ID is `identity` (fingerprint first), for the title and year of a reviewed
/// or remembered identity.
fn discdb_media_for<'a>(inputs: &LookupInputs<'a>, identity: tmdb::TmdbIdentity) -> Option<&'a discdb::DiscDbRecord> {
    [inputs.discdb_by_fingerprint, inputs.discdb_by_disc_id]
        .into_iter()
        .flatten()
        .find(|record| record.tmdb_identity() == Some(identity))
}

/// Steps 2 and 3: the step and the record it rests on. Both records with different TMDb IDs give step 3 with the
/// fingerprint's record (the fingerprint is the primary key, spec 5 and 8.1), and the disagreement is written to the
/// evidence; both records with one or no ID give step 2 with the record that has the ID (the fingerprint's when
/// neither has one, unless only the disc ID record has a title).
fn discdb_match<'a>(
    inputs: &LookupInputs<'a>,
    evidence: &mut Vec<String>,
) -> Option<(IdentityStep, &'a discdb::DiscDbRecord)> {
    match (inputs.discdb_by_disc_id, inputs.discdb_by_fingerprint) {
        (Some(by_id), Some(by_fingerprint)) => {
            evidence.push("TheDiscDB knows the disc ID and the fingerprint".to_string());
            match (by_id.tmdb_identity(), by_fingerprint.tmdb_identity()) {
                (Some(of_id), Some(of_fingerprint)) if of_id != of_fingerprint => {
                    evidence.push(format!(
                        "TheDiscDB's disc ID record names {} and its fingerprint record {}: the fingerprint's is used",
                        identity_text(of_id),
                        identity_text(of_fingerprint)
                    ));
                    Some((IdentityStep::DiscdbOne, by_fingerprint))
                }
                (Some(_), None) => Some((IdentityStep::DiscdbBoth, by_id)),
                (None, None) if by_fingerprint.title_and_year().is_none() && by_id.title_and_year().is_some() => {
                    Some((IdentityStep::DiscdbBoth, by_id))
                }
                _ => Some((IdentityStep::DiscdbBoth, by_fingerprint)),
            }
        }
        (Some(by_id), None) => {
            evidence.push("TheDiscDB knows the disc ID".to_string());
            Some((IdentityStep::DiscdbOne, by_id))
        }
        (None, Some(by_fingerprint)) => {
            evidence.push("TheDiscDB knows the fingerprint".to_string());
            Some((IdentityStep::DiscdbOne, by_fingerprint))
        }
        (None, None) => None,
    }
}

/// The search results with an identity (a movie or a show) that are plausible for `text`, in the answer's order.
fn plausible_for<'a>(
    search: &'a tmdb::TmdbSearch,
    text: &str,
) -> Vec<(tmdb::TmdbIdentity, &'a tmdb::TmdbSearchResult)> {
    search
        .results
        .iter()
        .filter_map(|result| result.identity().map(|identity| (identity, result)))
        .filter(|(_, result)| name::plausible(result, text))
        .collect()
}

/// The evidence sentence naming the plausible results `found` of `search`; `form` says by which form of the name when
/// it was not the cleaned name: the one with its tags kept (ruling H1), with its year kept (PU14-Y1) or without its
/// marks (`found_by_name`).
fn plausible_sentence(
    found: &[(tmdb::TmdbIdentity, &tmdb::TmdbSearchResult)],
    search: &tmdb::TmdbSearch,
    form: Option<(&str, &str)>,
) -> String {
    let mut sentence = format!("{} of {} search results are plausible", found.len(), search.results.len());
    if let Some((form, name)) = form {
        sentence.push_str(&format!(" by the name {form}, '{name}'"));
    }
    if !found.is_empty() {
        sentence.push_str(": ");
        sentence.push_str(&identity_list(found));
    }
    sentence
}

/// The search results with an identity (a movie or a show) that are plausible for `text`, in the answer's order, with
/// the evidence sentence naming them.
fn plausible_results<'a>(
    search: &'a tmdb::TmdbSearch,
    text: &str,
    evidence: &mut Vec<String>,
) -> Vec<(tmdb::TmdbIdentity, &'a tmdb::TmdbSearchResult)> {
    let found = plausible_for(search, text);
    evidence.push(plausible_sentence(&found, search, None));
    found
}

/// The results plausible for the disc's own name (spec 8.1, ruling H1): those matching the first of its longer forms
/// that any result matches (`name::longer_forms`), since the more specific name wins: `PIRANHA_3D` is Piranha 3D and
/// not Piranha, `BLADE_RUNNER_2049` is Blade Runner 2049 and not Blade Runner (PU14-Y1); otherwise the results matching
/// the cleaned name. Writes one evidence sentence.
fn plausible_by_name<'a>(
    search: &'a tmdb::TmdbSearch,
    disc_name: &name::DiscName,
    evidence: &mut Vec<String>,
) -> Vec<(tmdb::TmdbIdentity, &'a tmdb::TmdbSearchResult)> {
    for (kept, form) in name::longer_forms(disc_name) {
        let found = plausible_for(search, &form);
        if !found.is_empty() {
            evidence.push(plausible_sentence(&found, search, Some((kept, &form))));
            return found;
        }
    }
    plausible_results(search, &disc_name.cleaned, evidence)
}

/// The results the disc's own name finds, and whether only its forms without the marks found them (finding H1 of phase
/// 4b, the owner's yes of 2026-12-29): `plausible_by_name`'s, else, when that finds none and the name ends in a mark
/// for the part or a bracketed one for the edition, those plausible for the first form without them that has any
/// (`without_marks`). The same answer is read again and nothing more is asked of TMDb. A part mark stays when a result
/// is itself called a part of the shorter name (`names_a_part`): `Example Film Part 3` is then TMDb's
/// `Example Film Part III` and not `Example Film`. What only the shorter name finds is never sure, since another film
/// can have that name and the same length: `search_by_name` holds it at step 5 and `kind_match` does not read it.
/// Writes `plausible_by_name`'s sentence and, for a name that ends in a mark, one more.
fn found_by_name<'a>(
    search: &'a tmdb::TmdbSearch,
    disc_name: &name::DiscName,
    evidence: &mut Vec<String>,
) -> (Vec<(tmdb::TmdbIdentity, &'a tmdb::TmdbSearchResult)>, bool) {
    let found = plausible_by_name(search, disc_name, evidence);
    if !found.is_empty() {
        return (found, false);
    }
    let Some(short) = name::without_marks(disc_name) else { return (found, false) };
    let lists_a_part = |form: &&String| search.results.iter().any(|result| name::names_a_part(result, form));
    if let Some(form) = short.forms.iter().filter(|_| short.part).find(lists_a_part) {
        evidence.push(format!("the part mark stays: the search lists a part of '{form}', so it may be the title's"));
        return (found, false);
    }
    let by_form = short.forms.iter().map(|form| (form, plausible_for(search, form)));
    let Some((form, found)) = by_form.reduce(|kept, next| if kept.1.is_empty() { next } else { kept }) else {
        return (found, false);
    };
    evidence.push(plausible_sentence(&found, search, Some(("without its edition and part marks", form))));
    let shortened = !found.is_empty();
    (found, shortened)
}

/// The results of `search` that only the disc's name without its edition and part marks finds (`found_by_name`), in the
/// search's order; empty when the whole name finds one, or nothing does. The shorter name may have found the wrong
/// film, so the review sheet lists the other results after them. Pure. Def: finding H1 of phase 4b. Use:
/// `review_doc::candidates`.
pub fn only_without_marks(search: &tmdb::TmdbSearch, disc_name: &name::DiscName) -> Vec<tmdb::TmdbIdentity> {
    let (found, shortened) = found_by_name(search, disc_name, &mut Vec::new());
    found.into_iter().filter(|_| shortened).map(|(identity, _)| identity).collect()
}

/// Several plausible results narrowed to those of `kind`, then to those of `year`, each only when some but not all
/// match (see `identify`); the kind narrowing is skipped when `kind` is None (a TheDiscDB entry that states no kind,
/// whose search the structural kind never narrows). The disc name's search uses the result only to pick the identity
/// shown; the entry's search takes it as its answer.
fn prefer_results<'a>(
    found: Vec<(tmdb::TmdbIdentity, &'a tmdb::TmdbSearchResult)>,
    kind: Option<Kind>,
    year: Option<i32>,
    evidence: &mut Vec<String>,
) -> Vec<(tmdb::TmdbIdentity, &'a tmdb::TmdbSearchResult)> {
    let mut picked = found;
    if let (true, Some(kind)) = (picked.len() > 1, kind) {
        let wanted = tmdb::TmdbKind::from(kind);
        let of_kind: Vec<(tmdb::TmdbIdentity, &tmdb::TmdbSearchResult)> =
            picked.iter().copied().filter(|(identity, _)| identity.kind == wanted).collect();
        if !of_kind.is_empty() && of_kind.len() < picked.len() {
            evidence.push(format!("preferring {} results leaves {}", wanted.as_str(), identity_list(&of_kind)));
            picked = of_kind;
        }
    }
    if let (true, Some(year)) = (picked.len() > 1, year) {
        let of_year: Vec<(tmdb::TmdbIdentity, &tmdb::TmdbSearchResult)> =
            picked.iter().copied().filter(|(_, result)| result.year() == Some(year)).collect();
        if !of_year.is_empty() && of_year.len() < picked.len() {
            evidence.push(format!("preferring results from {year} leaves {}", identity_list(&of_year)));
            picked = of_year;
        }
    }
    picked
}

/// A TheDiscDB entry without a TMDb ID, searched by its title and year (8.1 "If the entry has no TMDb ID, TMDb is
/// searched with the entry's title and year"). TMDb's `/search/multi` takes no year, so the year is checked here: one
/// plausible result whose kind or year contradicts what TheDiscDB states (8.2 "TheDiscDB states the kind") is step 5
/// with that result's identity, never the TheDiscDB step.
fn search_by_entry<'a>(
    inputs: &LookupInputs<'a>,
    step: IdentityStep,
    record: &'a discdb::DiscDbRecord,
    title: &str,
    year: Option<i32>,
    evidence: &mut Vec<String>,
) -> IdentityFound<'a> {
    let Some(search) = inputs.search else {
        evidence.push("no TMDb search answer is in hand".to_string());
        return IdentityFound::at(IdentityStep::Nothing);
    };
    let found = plausible_results(search, title, evidence);
    let picked = prefer_results(found, record.kind(), year, evidence);
    match picked.as_slice() {
        [] => IdentityFound::at(IdentityStep::Nothing),
        [(identity, result)] => {
            let wrong_kind = record.kind().is_some_and(|stated| tmdb::TmdbKind::from(stated) != identity.kind);
            let wrong_year = matches!((year, result.year()), (Some(stated), Some(found)) if stated != found);
            if wrong_kind || wrong_year {
                evidence.push(format!("{} is not TheDiscDB's kind and year", identity_text(*identity)));
                IdentityFound {
                    tmdb: Some(*identity),
                    result: Some(*result),
                    plausible: vec![*identity],
                    ..IdentityFound::at(IdentityStep::TmdbSeveral)
                }
            } else {
                IdentityFound {
                    tmdb: Some(*identity),
                    media: Some(record),
                    result: Some(*result),
                    plausible: vec![*identity],
                    ..IdentityFound::at(step)
                }
            }
        }
        several => IdentityFound {
            plausible: several.iter().map(|(identity, _)| *identity).collect(),
            ..IdentityFound::at(IdentityStep::TmdbSeveral)
        },
    }
}

/// Steps 4 to 6: the search on the disc's own cleaned name. Step 4 needs a passed runtime check of the one result
/// picked, and either exactly one plausible result or several of which that result is the only one of its kind, so
/// that preferring the structural kind left it and every other is of the other kind (8.1 row 4; the owner's ruling A2
/// of 2026-11-23, pull request 7's notes, which adds one evidence sentence). Any other several plausible results stay
/// step 5 (row 5), with the one result of the structural kind shown when there is one. A result matching the name
/// with its tags kept is the only plausible one (`plausible_by_name`, ruling H1). What only the name without its
/// edition and part marks finds is step 5 too, also when the runtime check passes (`found_by_name`), and so is a film
/// whose disc's name gives disc 2 or higher (the owner, 2026-12-29): such a disc can hold an extra as long as the film.
fn search_by_name<'a>(
    inputs: &LookupInputs<'a>,
    kind: Kind,
    runtime: &RuntimeFacts,
    evidence: &mut Vec<String>,
) -> IdentityFound<'a> {
    let Some(disc_name) = inputs.name else {
        evidence.push("the disc has no name: TMDb is not searched".to_string());
        return IdentityFound::at(IdentityStep::Nothing);
    };
    if disc_name.generic {
        evidence.push(format!("name '{}' is generic: TMDb is not searched", disc_name.raw));
        return IdentityFound::at(IdentityStep::Nothing);
    }
    let Some(search) = inputs.search else {
        evidence.push("no TMDb search answer is in hand".to_string());
        return IdentityFound::at(IdentityStep::Nothing);
    };
    let (found, shortened) = found_by_name(search, disc_name, evidence);
    let several = found.len() > 1;
    let every_plausible: Vec<tmdb::TmdbIdentity> = found.iter().map(|(identity, _)| *identity).collect();
    let picked = prefer_results(found, Some(kind), None, evidence);
    match picked.as_slice() {
        [] => IdentityFound::at(IdentityStep::Nothing),
        [(identity, result)] => {
            let runtime_check = check_runtime(*identity, inputs.record, runtime, disc_name.season, evidence);
            // Ruling A2: several plausible results reach step 4 only when the picked one is the only one of its kind.
            let only_of_its_kind = every_plausible.iter().filter(|other| other.kind == identity.kind).count() == 1;
            // A film's second disc often holds its extras, and one of them can run as long as the film.
            let later_disc = name::dropped_disc_number(&disc_name.raw)
                .filter(|disc| *disc >= 2 && identity.kind == tmdb::TmdbKind::Movie);
            let step = match (runtime_check, several, only_of_its_kind) {
                _ if shortened => {
                    evidence.push("found only without those marks: step 5, so the owner confirms it (8.1)".to_string());
                    IdentityStep::TmdbSeveral
                }
                (Some(true), false, _) | (Some(true), true, true) if let Some(disc) = later_disc => {
                    evidence.push(format!(
                        "a film on disc {disc} found only by its name: step 5, so the owner confirms it (8.1)"
                    ));
                    IdentityStep::TmdbSeveral
                }
                (Some(true), false, _) => IdentityStep::TmdbOne,
                (Some(true), true, true) => {
                    evidence.push(format!(
                        "the only plausible {} result passes the runtime check: step 4 (8.1 row 4, ruling A2 of \
                         2026-11-23)",
                        identity.kind.as_str()
                    ));
                    IdentityStep::TmdbOne
                }
                _ => IdentityStep::TmdbSeveral,
            };
            IdentityFound {
                tmdb: Some(*identity),
                result: Some(*result),
                plausible: every_plausible,
                runtime_check,
                ..IdentityFound::at(step)
            }
        }
        _ => IdentityFound { plausible: every_plausible, ..IdentityFound::at(IdentityStep::TmdbSeveral) },
    }
}

/// The runtime check of `identity`'s own kind over its fetched record: None when no record of that identity is in
/// hand, or when the record has no runtime (a movie) or no episode runtime for the parsed season, or for the whole
/// series when none was parsed (a show). The evidence sentence of the last case names the season it looked in.
fn check_runtime(
    identity: tmdb::TmdbIdentity,
    record: Option<&tmdb::TmdbRecord>,
    runtime: &RuntimeFacts,
    season: Option<u32>,
    evidence: &mut Vec<String>,
) -> Option<bool> {
    let Some(record) = record.filter(|record| record.identity == identity) else {
        evidence.push(format!("no runtime check: no TMDb record for {}", identity_text(identity)));
        return None;
    };
    let outcome = match identity.kind {
        tmdb::TmdbKind::Movie => record.runtime.map(|minutes| movie_runtime_ok(runtime, Some(minutes))),
        tmdb::TmdbKind::Tv => {
            let minutes = record.episode_runtimes(season);
            if minutes.is_empty() {
                None
            } else {
                Some(tv_runtime_ok(runtime, &minutes))
            }
        }
    };
    evidence.push(match outcome {
        Some(true) => "the runtime check passes".to_string(),
        Some(false) => "the runtime check fails".to_string(),
        None => match (identity.kind, season) {
            (tmdb::TmdbKind::Movie, _) => {
                format!("no runtime check: the TMDb record for {} has no runtime", identity_text(identity))
            }
            (tmdb::TmdbKind::Tv, Some(n)) => format!(
                "no runtime check: the TMDb record for {} has no episode runtime for season {n}",
                identity_text(identity)
            ),
            (tmdb::TmdbKind::Tv, None) => {
                format!("no runtime check: the TMDb record for {} has no episode runtime", identity_text(identity))
            }
        },
    });
    outcome
}

/// Title, year and original language of the identity reached: from the fetched record when its identity is that one,
/// else from TheDiscDB's media, else from the one plausible result; the original language only from the record.
fn describe_identity(
    identity: Option<tmdb::TmdbIdentity>,
    record: Option<&tmdb::TmdbRecord>,
    media: Option<&discdb::DiscDbRecord>,
    result: Option<&tmdb::TmdbSearchResult>,
) -> (Option<String>, Option<i32>, Option<String>) {
    let Some(identity) = identity else {
        return (None, None, None);
    };
    if let Some(record) = record.filter(|record| record.identity == identity) {
        return (Some(record.title.clone()), record.year, record.original_language.clone());
    }
    if let Some((title, year)) = media.and_then(|media| media.title_and_year()) {
        return (Some(title), year, None);
    }
    if let Some(result) = result {
        let title = result.display_title();
        return ((!title.is_empty()).then(|| title.to_string()), result.year(), None);
    }
    (None, None, None)
}

#[cfg(test)]
mod tests;
