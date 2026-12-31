//! English subtitle tracks, design spec 8.7, under the policy of D20. Task 9 builds the evidence the rule decides on:
//! "Set aside first" (with the section's first sentence: every stream in another language is dropped), "Events" (the
//! 10% full rule over the event counts that 6.4 step 10 measures), "Alignment" (the three timing bands and the groups
//! they make) and "Dialogue group" (its picks, in the spec's order). Task 10 adds "Regular and SDH", "Commentary or
//! trivia", "Forced", "Other tracks", the confidence table and "Text" to this file. The event start times arrive in
//! `SubtitleFacts`: Task 12's `verify::subtitle_events` counts them from a recording with `subtitle::align::events`,
//! phase 2 from the file being decided; nothing here reads a file (spec 4.2, RP19). Where nothing was measured, the
//! counts that MakeMKV wrote into the file stand in for them (the what-to-keep design, part 10.2). The user's answers
//! then say which tracks stay, in every chosen language (its parts 5.2 and 9.2 to 9.4); `SubtitleDrop::choice` names
//! the choice behind each reason. Written from the spec (RP20); used by Tasks 10, 13, 16 and 18.

use std::collections::{BTreeMap, BTreeSet};

use crate::codec::Family;
use crate::disc::{Flags, Stream, StreamKind, Title};
use crate::keep::{Governs, Key};
use crate::lang::{is_english, is_no_language, norm_lang};
use crate::lookup::discdb::DiscDbTitle;
use crate::lookup::DescriptionKind;
use crate::remembered::{SubtitleOverride, SubtitleOverrideEntry};
use crate::settings::Settings;
use crate::subtitle::align::aligned;
use crate::subtitle::text::Decision;

/// The roles of a kept subtitle track (spec 8.7 "Regular and SDH" and "Forced", 8.10's order), defined in
/// `tracks` by Task 1 for the review overrides and re-exported here beside the rule that assigns them.
pub use crate::tracks::SubtitleRole;

/// Facts for one title's subtitle streams, keyed by SCAN stream number: what 6.4 steps 7 and 10 measured, what
/// TheDiscDB and the text rule said, and the remembered and review overrides (spec 5, 11). Task 10's `decide_subtitles`
/// reads every field; at planning time every field is empty. Spec 8.7.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubtitleFacts<'a> {
    /// 6.4 step 10: event start times per stream (align::events with settings.sub_clear_max_bytes for image streams, 0
    /// for text streams). A stream absent here has no evidence (step 10 skipped: one English stream).
    pub events: BTreeMap<u32, Vec<f64>>,
    /// How many events each subtitle track of the file has by the file's own counts (`keep::counted_events`); None
    /// where the file does not say. They count for a stream that `events` does not have. Empty for the rules from
    /// before the choices. The what-to-keep design, part 10.2 (KP4-R3).
    pub counts: BTreeMap<u32, Option<usize>>,
    /// Streams MakeMKV removed as empty (`verify::removed_scan_streams`).
    pub removed: BTreeSet<u32>,
    /// TheDiscDB's title when it reconciles (8.7 "the one TheDiscDB describes as subtitles or SDH").
    pub discdb: Option<&'a DiscDbTitle>,
    /// The text rule's decisions (`crate::subtitle::text::Decision`, from `text::decide`) keyed by scan stream, when OCR
    /// text was read. A caller passes the text it has; `decide_subtitles` uses it only where 6.4 step 10 runs
    /// (`step10_runs`: two or more English or no-language subtitle streams in the file), so a title with one English
    /// track keeps it as "English" without the text (8.7 "Text").
    pub text: Option<&'a BTreeMap<u32, Decision>>,
    /// The remembered overrides of this title (spec 5): the `RememberedTitle.subtitles` of the remembered title
    /// `remembered::matched_titles` matched to this scan title.
    pub remembered: Option<&'a [SubtitleOverrideEntry]>,
    /// Whether the file with those overrides settles the title's subtitles (`Remembered::settles_subtitles`, KP3-E23):
    /// as long as `reviewed` has no answer, `decide_subtitles` asks nothing about them.
    pub settled: bool,
    /// The owner's Override tracks for this title (spec 11), by scan stream; they win over remembered ones. Task 13 passes
    /// `overrides.subtitles_of(title.number)` (that title's entries of `Overrides.subtitles`, by stream).
    pub reviewed: Option<&'a BTreeMap<u32, SubtitleOverride>>,
    /// Design part 10.8 (P19): the streams 6.4 step 10 did not read, by scan stream, each with its reason (`time cap of
    /// {s} s reached after {k} of {m} events`, or the error), as `subs-ocr\summary.json` names them. Each gives one
    /// note subtitle_text_unread; while any is here `decide_subtitles` compares no text for the title. Def: T5-2.
    /// Use: T5-2, T5-15.
    pub unread: BTreeMap<u32, String>,
}

/// Why a subtitle stream was dropped (spec 8.7, and the overrides of spec 5 and 11), then the three reasons of the
/// what-to-keep design (part 5.2). Serialised as `{"why": "<snake case>"}`. `choice` names the choice behind it. Spec
/// 8.7.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "why")]
pub enum SubtitleDrop {
    /// A stream in a language that is not chosen (8.7's first sentence), forced-only streams of that language included;
    /// every stream when no subtitles are wanted.
    OtherLanguage,
    /// A derived forced-only stream that turned out empty: MakeMKV removed it (`MSG:4047`) or it has no events.
    DerivedForcedOnlyEmpty,
    /// A derived forced-only stream with events that 8.7 "Forced" did not keep.
    DerivedForcedOnlyUnused,
    /// A DVD stream flagged director's comments (flags 1 or 2), 8.7 "Set aside first".
    DirectorsComments,
    /// A full track outside the dialogue group (8.7 "Commentary or trivia", R6).
    OutsideDialogueGroup,
    /// A track that is not full and has FORCED_MAX_EVENTS events or more (8.7 "Other tracks", with the note
    /// partial_subtitle_dropped).
    Partial,
    /// A track of the dialogue group beyond the two 8.7 "Regular and SDH" keeps (D20: two dialogue tracks with the same
    /// dialogue and neither SDH, keep one).
    ExtraDialogueTrack,
    /// A forced candidate after the one 8.7 "Forced" keeps ("Keep at most one").
    ExtraForced,
    /// The closed-caption stream when the dialogue group already has an SDH track (8.7 "Regular and SDH").
    ClosedCaptionsUnused,
    /// A counted stream with no events that 8.7 keeps in no role: MakeMKV removed it as empty (`MSG:4047`), 6.4 step 10
    /// or the file's counts found nothing in it, or there is neither a measure nor an entry in the counts (two or more
    /// English streams and no evidence). A track that has an entry without a number is never called so. Task 10.
    NoEvents,
    /// A remembered decision dropped it (spec 5); in the rules from before the choices also one that marks it as
    /// commentary (`SaidCommentary`).
    Remembered,
    /// The owner's review dropped it (spec 11 "Override tracks"); in the rules from before the choices also when it
    /// marks it as commentary (`SaidCommentary`).
    Reviewed,
    /// An ordinary track or one for the deaf, where the language has both and one kind is kept (`subtitles_for_deaf`).
    NotThatKind,
    /// A track for the parts in another language, while those are left out (`foreign_parts`).
    PartsOnly,
    /// The user said that it is a commentary, and special subtitles are left out.
    SaidCommentary,
}

impl SubtitleDrop {
    /// The user's choices behind this reason, or why it is no matter of taste. The what-to-keep design, part 5.2.
    pub fn choice(&self) -> Governs {
        match self {
            SubtitleDrop::OtherLanguage => Governs::Choice(&[Key::SubtitleLanguages]),
            SubtitleDrop::DirectorsComments | SubtitleDrop::OutsideDialogueGroup | SubtitleDrop::SaidCommentary => {
                Governs::Choice(&[Key::SpecialSubtitles])
            }
            SubtitleDrop::DerivedForcedOnlyUnused
            | SubtitleDrop::Partial
            | SubtitleDrop::ExtraDialogueTrack
            | SubtitleDrop::ExtraForced
            | SubtitleDrop::ClosedCaptionsUnused => Governs::Choice(&[Key::FurtherSubtitles]),
            SubtitleDrop::DerivedForcedOnlyEmpty | SubtitleDrop::NoEvents => {
                Governs::Fact("no subtitles were found in the track")
            }
            SubtitleDrop::Remembered => Governs::Fact("the user's word for this very disc, from an earlier rip of it"),
            SubtitleDrop::Reviewed => Governs::Fact("the user's word for this very disc, from its review"),
            SubtitleDrop::NotThatKind => Governs::Choice(&[Key::SubtitlesForDeaf]),
            SubtitleDrop::PartsOnly => Governs::Choice(&[Key::ForeignParts]),
        }
    }
}

/// Spec 8.7's three alignment bands: Same when the larger aligned share is at least `subs_same_min`, Different when it is
/// at most `subs_diff_max`, Between otherwise (which raises `subtitle_ambiguous`). Spec 8.7 "Alignment".
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Band {
    Same,
    Different,
    Between,
}

/// Spec 14's fixed share of 8.7 "Events": a track is full with at least 10% as many events as the largest English
/// track. Equal to `text::Rule::default().FULL_SHARE` (pinned by a test; Global Constraints' one-copy rule).
pub const FULL_SHARE: f64 = 0.10;

/// Spec 14's fixed limit of 8.7 "Forced" and "Other tracks": a separately authored forced track has fewer events; a
/// track that is not full with this many or more is dropped. Equal to `text::Rule::default().FORCED_MAX_EVENTS` (pinned
/// by a test).
pub const FORCED_MAX_EVENTS: usize = 150;

/// Which of spec 8.7's picks chose the dialogue group, in the spec's order. Spec 8.7 "Dialogue group".
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialoguePick {
    /// "With one full track, it is the dialogue track."
    OneFull,
    /// "the one containing the parent of a forced-only stream that has events".
    ForcedParent,
    /// "else the one TheDiscDB describes as subtitles or SDH".
    Described,
    /// "else the largest group if it has two or more tracks".
    Largest,
}

/// What spec 8.7's "Set aside first" takes out of counting, alignment and grouping, and the streams left to count. Every
/// subtitle stream of the title is in exactly one list. Spec 8.7.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SetAside {
    /// English or no-language derived forced-only streams (flags 4096 and 2048) with their parent (`parent_of`), in scan
    /// order.
    pub forced_only: Vec<(u32, Option<u32>)>,
    /// DVD streams flagged 1 or 2 (director's comments): dropped (DirectorsComments). A DVD title is one with
    /// attribute 24 (`Title.dvd_title` is Some); a Blu-ray stream flagged 1 or 2 is counted.
    pub directors_comments: Vec<u32>,
    /// The closed-caption stream (codec family ClosedCaptions), when the title has one.
    pub closed_captions: Option<u32>,
    /// Subtitle streams in another language, forced-only ones included (dropped, OtherLanguage), in scan order.
    pub other_language: Vec<u32>,
    /// The English and no-language streams left to count, in scan order (a DVD stream flagged forced, 4096 without
    /// 2048, included).
    pub counted: Vec<u32>,
}

/// Spec 8.7 "Set aside first" and its first sentence (other languages dropped), over the title's subtitle streams in
/// scan order. Each stream is tested in this order and lands in the first list that takes it: a language that is neither
/// English nor no-language goes to `other_language`; a derived forced-only stream (flags 4096 and 2048) to
/// `forced_only`, with its parent; on a DVD title (one with attribute 24, the DVD title number) a stream flagged 1 or 2
/// to `directors_comments`; the first closed-caption stream to `closed_captions`; every other stream to `counted`. A
/// Blu-ray stream flagged 1 or 2 is counted (the spec sets aside DVD streams only), and so is a second closed-caption
/// stream. Spec 8.7.
pub fn set_aside(title: &Title) -> SetAside {
    let subtitles = title.streams_of(StreamKind::Subtitles);
    let dvd = title.dvd_title.is_some();
    let mut out = SetAside {
        forced_only: Vec::new(),
        directors_comments: Vec::new(),
        closed_captions: None,
        other_language: Vec::new(),
        counted: Vec::new(),
    };
    for stream in &subtitles {
        if !english_or_none(stream.language.as_deref()) {
            out.other_language.push(stream.number);
        } else if stream.flags.derived_forced_only() {
            out.forced_only.push((stream.number, parent_of(&subtitles, stream.number)));
        } else if dvd && directors_comments(stream.flags) {
            out.directors_comments.push(stream.number);
        } else if stream.codec.family == Family::ClosedCaptions && out.closed_captions.is_none() {
            out.closed_captions = Some(stream.number);
        } else {
            out.counted.push(stream.number);
        }
    }
    out
}

/// The nearest preceding non-derived subtitle stream of the same language as stream `forced_only`, searching `streams`
/// backwards from it (streams of other kinds and streams flagged 2048 are skipped); None when there is none, when no
/// stream of `streams` is numbered `forced_only`, or when only other languages precede it: a forced-only stream is never
/// adopted by another language (Review Focus 4). Spec 8.7 "Set aside first".
pub fn parent_of(streams: &[&Stream], forced_only: u32) -> Option<u32> {
    let at = streams.iter().position(|stream| stream.number == forced_only)?;
    let language = streams[at].language.as_deref();
    streams[..at]
        .iter()
        .rev()
        .find(|stream| {
            stream.kind == StreamKind::Subtitles
                && !stream.flags.has(Flags::DERIVED)
                && same_language(stream.language.as_deref(), language)
        })
        .map(|stream| stream.number)
}

/// English ("eng" or "en") or no language (lang::is_no_language): the streams 8.7 counts. Spec 8.7, 8.6 "Languages".
pub(crate) fn english_or_none(language: Option<&str>) -> bool {
    is_no_language(language) || language.is_some_and(is_english)
}

/// Whether 6.4 step 10 runs for `title` as its file holds it: true when the title has two or more English or
/// no-language subtitle streams (`english_or_none`) that are not in `removed` (the streams MakeMKV
/// removed, `verify::removed_scan_streams`). Every such stream counts, the derived forced-only streams and the closed
/// captions included; streams in another language never do. `title` is the title as the rip's file holds it (narrowed to the rip's selection,
/// `verify::rip_title`), so a stream the rip left out is not counted. Step 10 measures the subtitle evidence and reads
/// the text only where this holds; a title with exactly one English subtitle stream skips it and keeps that track as
/// "English" without the text (8.7 "Text"). The one copy of the rule: `decide_subtitles` uses the text rule's decisions
/// only where it holds, and phase 2's engine asks it whether to run step 10. Spec 6.4 step 10, 8.7 "Text". Def: final
/// review (E2, I1, X1). Use: `decide_subtitles`, `lazymkv-dev decide`, phase 2.
pub fn step10_runs(title: &Title, removed: &BTreeSet<u32>) -> bool {
    title
        .streams_of(StreamKind::Subtitles)
        .iter()
        .filter(|stream| english_or_none(stream.language.as_deref()) && !removed.contains(&stream.number))
        .count()
        >= 2
}

/// Two attribute 3 codes name the same language: both no language; both English ("eng" or "en"); or equal through
/// lang::norm_lang (which joins the bibliographic and terminology codes of one language). A no-language code and a
/// language code are never the same language. Spec 8.7 "of the same language".
fn same_language(a: Option<&str>, b: Option<&str>) -> bool {
    if is_no_language(a) || is_no_language(b) {
        return is_no_language(a) && is_no_language(b);
    }
    if a.is_some_and(is_english) && b.is_some_and(is_english) {
        return true;
    }
    norm_lang(a) == norm_lang(b)
}

/// Flags 1 or 2: director's comments or alternate director's comments (spec 9.5; 8.7 "DVD streams flagged director's
/// comments").
pub(crate) fn directors_comments(flags: Flags) -> bool {
    flags.has(Flags::DIRECTORS_COMMENTS) || flags.has(Flags::ALT_DIRECTORS_COMMENTS)
}

/// Spec 8.7 "Events": a track is full when it has at least 10% (FULL_SHARE) as many events as the largest English track,
/// `largest` being that track's count, compared as the text rule compares it (`events as f64 >= FULL_SHARE * largest as
/// f64`, `subtitle::text`), which for a whole number of events is `events >= ceil(FULL_SHARE * largest)`. A track with 0
/// events is never full. Spec 8.7, 14 (the fixed 10%).
pub fn is_full(events: usize, largest: usize) -> bool {
    events > 0 && events as f64 >= FULL_SHARE * largest as f64
}

/// Spec 8.7 "Alignment": the larger of `aligned(a, b)` and `aligned(b, a)` (subtitle::align::aligned, the share of the
/// first list's starts within settings.subs_tolerance_s() of some start of the second), and its band: Same when it is at
/// least settings.subs_same_min, else Different when it is at most settings.subs_diff_max, else Between. Both lists are
/// sorted first (aligned needs its second list sorted; the caller's order never changes the answer). Two lists without
/// events share 0.0, Different. Reads settings.subs_tolerance_ms, subs_same_min and subs_diff_max. Spec 8.7, 14.
pub fn band(a: &[f64], b: &[f64], settings: &Settings) -> (f64, Band) {
    let tolerance = settings.subs_tolerance_s();
    let (a, b) = (sorted(a), sorted(b));
    let larger = aligned(&a, &b, tolerance).max(aligned(&b, &a, tolerance));
    let which = if larger >= settings.subs_same_min {
        Band::Same
    } else if larger <= settings.subs_diff_max {
        Band::Different
    } else {
        Band::Between
    };
    (larger, which)
}

/// A sorted copy of event start times (ascending, `f64::total_cmp`).
fn sorted(starts: &[f64]) -> Vec<f64> {
    let mut out = starts.to_vec();
    out.sort_by(f64::total_cmp);
    out
}

/// Spec 8.7 "Alignment" over the full tracks (stream number and event starts, in scan order): every pair is banded with
/// `band`; two tracks share a group when their band is Same, transitively (A with B and B with C puts A, B and C in one
/// group even when A and C are Different); `ambiguous` is true when any pair is Between (8.7: "In between: review
/// reason subtitle_ambiguous", which Task 10 raises). Groups come in order of their first stream, each listing its
/// streams in `full`'s order. Reads settings.subs_tolerance_ms, subs_same_min and subs_diff_max through `band`. Spec 8.7.
pub fn alignment_groups(full: &[(u32, &[f64])], settings: &Settings) -> (Vec<Vec<u32>>, bool) {
    // parent[i] is a track of i's group listed no later than i; the root of a group is its first track.
    let mut parent: Vec<usize> = (0..full.len()).collect();
    let mut ambiguous = false;
    for i in 0..full.len() {
        for j in (i + 1)..full.len() {
            match band(full[i].1, full[j].1, settings).1 {
                Band::Same => {
                    let (a, b) = (root(&parent, i), root(&parent, j));
                    if a != b {
                        parent[a.max(b)] = a.min(b);
                    }
                }
                Band::Between => ambiguous = true,
                Band::Different => {}
            }
        }
    }
    let mut groups: Vec<Vec<u32>> = Vec::new();
    let mut group_of_root: BTreeMap<usize, usize> = BTreeMap::new();
    for (at, (number, _)) in full.iter().enumerate() {
        let first = root(&parent, at);
        let index = match group_of_root.get(&first) {
            Some(&index) => index,
            None => {
                groups.push(Vec::new());
                group_of_root.insert(first, groups.len() - 1);
                groups.len() - 1
            }
        };
        groups[index].push(*number);
    }
    (groups, ambiguous)
}

/// The first track of `at`'s group: follows `parent` until a track is its own parent.
fn root(parent: &[usize], mut at: usize) -> usize {
    while parent[at] != at {
        at = parent[at];
    }
    at
}

/// Spec 8.7 "Dialogue group", over `groups` (alignment_groups' result), with the spec's picks in order: exactly one full
/// track overall (one group of one track) is OneFull; else the one group holding a stream of `forced_parents` (the
/// parents of forced-only streams that have events) is ForcedParent; else the one group holding a stream whose
/// `described` kinds (`tracks::audio::descriptions`) include Dialogue or Sdh is Described; else the largest group when
/// it has two or more tracks (two or more groups of that size tie and pick nothing: None, so the caller raises
/// subtitle_ambiguous; position never chooses the dialogue group, D15) is Largest; else None (the caller raises
/// subtitle_ambiguous). Forced parents in two or more groups contradict each other: None (subtitle_ambiguous);
/// descriptions in two or more groups name no group, and the largest group is tried. Returns the group's index and the
/// pick. Spec 8.7, D15.
pub fn dialogue_group(
    groups: &[Vec<u32>],
    forced_parents: &[u32],
    described: &BTreeMap<u32, Vec<DescriptionKind>>,
) -> Option<(usize, DialoguePick)> {
    if groups.len() == 1 && groups[0].len() == 1 {
        return Some((0, DialoguePick::OneFull));
    }
    let holding: Vec<usize> = groups
        .iter()
        .enumerate()
        .filter(|(_, group)| group.iter().any(|stream| forced_parents.contains(stream)))
        .map(|(index, _)| index)
        .collect();
    match holding.as_slice() {
        [index] => return Some((*index, DialoguePick::ForcedParent)),
        [] => {}
        _ => return None,
    }
    let says_dialogue = |stream: u32| {
        described.get(&stream).is_some_and(|kinds| {
            kinds.iter().any(|kind| matches!(kind, DescriptionKind::Dialogue | DescriptionKind::Sdh))
        })
    };
    if let Some(index) = only_group(groups, says_dialogue) {
        return Some((index, DialoguePick::Described));
    }
    let largest = groups.iter().map(Vec::len).max().unwrap_or(0);
    if largest >= 2 && groups.iter().filter(|group| group.len() == largest).count() == 1 {
        let index = groups.iter().position(|group| group.len() == largest)?;
        return Some((index, DialoguePick::Largest));
    }
    None
}

/// The index of the one group holding a stream for which `holds` is true; None when no group or two or more groups do.
/// Used by the Described pick only (split descriptions fall through to the largest group; split forced parents do not).
fn only_group(groups: &[Vec<u32>], holds: impl Fn(u32) -> bool) -> Option<usize> {
    let mut found = groups.iter().enumerate().filter(|(_, group)| group.iter().any(|&stream| holds(stream)));
    let (index, _) = found.next()?;
    if found.next().is_some() {
        None
    } else {
        Some(index)
    }
}

pub(crate) use roles::{language_of, place_of};
pub use roles::{
    confidence, decide_subtitles, text_disagreements, unread_detail, unsettled, SubtitleCase, SubtitleDecision,
    SubtitleTrack, SUBTITLE_ALIGNMENT_CONFIDENCE, SUBTITLE_AMBIGUOUS_CONFIDENCE, SUBTITLE_FLAGS_CONFIDENCE,
    SUBTITLE_ONE_FULL_CONFIDENCE,
};

mod roles {
    //! Spec 8.7 from "Regular and SDH" to the confidence table, and 8.7 "Text" (D20, D23, section 17 row 14's
    //! fallback): the roles of the kept English subtitle tracks, the forced track, the drops of every other subtitle
    //! stream, the confidence of the subtitle decision and the reviews the text rule adds; then the remembered and
    //! review overrides of spec 5 and 11. Before the overrides stand the parts of the what-to-keep design: the tracks
    //! of the other chosen languages by their marks (`by_marks`), what the answers keep (`by_answers`) and which doubts
    //! are asked about (`treated_alike`). Built on the evidence half of this file (8.7 "Set aside first" to "Dialogue
    //! group": `set_aside`, `is_full`, `band`, `alignment_groups`, `dialogue_group`). A private module with its own
    //! `use` lines, so that its names never meet those of the evidence half; the `pub use` line above it re-exports its
    //! public items as `tracks::subtitle::*`. Written from the spec (RP20). Used by Tasks 11, 13, 16 and 18.

    use std::collections::{BTreeMap, BTreeSet};

    use crate::codec::Family;
    use crate::disc::{Flags, Stream, StreamKind, Title};
    use crate::keep::{Answers, DeafSubtitles, Key, Languages, SubtitleLanguages};
    use crate::lang::{is_no_language, Wanted};
    use crate::lookup::{DescriptionKind, REMEMBERED_CONFIDENCE};
    use crate::remembered::{apply_subtitles, subtitle_marks, By, SubtitleOverride};
    use crate::review::{Note, Noted, ReviewReason};
    use crate::settings::Settings;
    use crate::subtitle::text::{Decision, Role, COMMENTARY_NOTE};
    use crate::tracks::audio::descriptions;
    use crate::tracks::{subtitle_name, SubtitleRole};

    use super::{
        alignment_groups, band, dialogue_group, directors_comments, english_or_none, is_full, parent_of, set_aside,
        step10_runs, Band, DialoguePick, SetAside, SubtitleDrop, SubtitleFacts, FORCED_MAX_EVENTS,
    };

    // ------------------------------------------------------------------ the confidence table

    /// Spec 8.7's confidence table, first row: flags or database descriptions decide every track, or the title has no
    /// English subtitle stream. Def: T10. Use: T10, T13.
    pub const SUBTITLE_FLAGS_CONFIDENCE: f64 = 0.95;
    /// Second row: exactly one full English track. Def: T10. Use: T10, T13.
    pub const SUBTITLE_ONE_FULL_CONFIDENCE: f64 = 0.90;
    /// Third row: alignment decides between two or more full tracks, with every pair outside the in-between band.
    /// Def: T10. Use: T10, T13.
    pub const SUBTITLE_ALIGNMENT_CONFIDENCE: f64 = 0.85;
    /// Fourth row: subtitle_ambiguous was raised. Def: T10. Use: T10, T13.
    pub const SUBTITLE_AMBIGUOUS_CONFIDENCE: f64 = 0.60;

    /// The confidence rows of 8.7's table. The first row has two cases: flags or descriptions decided (no English or
    /// no-language stream was left to counting and timing, or every counted one was kept by its flag or by its
    /// TheDiscDB description), and no English subtitle stream at all. Spec 8.7. Def: T10. Use: T10, T13.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum SubtitleCase {
        /// Row 1: flags or database descriptions decide every track.
        FlagsOrDescriptions,
        /// Row 1: the title has no English or no-language subtitle stream, or English subtitles are not chosen: the
        /// case speaks of English alone (KP2-R4).
        NoEnglish,
        /// Row 2: exactly one full English track, and the one-stream fallback of section 17 row 14 (b).
        OneFull,
        /// Row 3: alignment decided between two or more full tracks, or the file's counts where not all were timed.
        Alignment,
        /// Row 4: subtitle_ambiguous was raised. A doubt that the answers settle does not count.
        Ambiguous,
    }

    impl SubtitleCase {
        /// Every case, in the table's order. Spec 8.7.
        pub const ALL: [SubtitleCase; 5] = [
            SubtitleCase::FlagsOrDescriptions,
            SubtitleCase::NoEnglish,
            SubtitleCase::OneFull,
            SubtitleCase::Alignment,
            SubtitleCase::Ambiguous,
        ];

        /// The snake_case spelling, as serde writes it. Spec 8.7.
        pub fn as_str(self) -> &'static str {
            match self {
                SubtitleCase::FlagsOrDescriptions => "flags_or_descriptions",
                SubtitleCase::NoEnglish => "no_english",
                SubtitleCase::OneFull => "one_full",
                SubtitleCase::Alignment => "alignment",
                SubtitleCase::Ambiguous => "ambiguous",
            }
        }
    }

    impl std::str::FromStr for SubtitleCase {
        type Err = String;

        /// Only the `as_str` spellings.
        fn from_str(text: &str) -> Result<SubtitleCase, String> {
            SubtitleCase::ALL
                .into_iter()
                .find(|case| case.as_str() == text)
                .ok_or_else(|| format!("not a subtitle confidence case: {text}"))
        }
    }

    /// The table's value for a case (FlagsOrDescriptions and NoEnglish 0.95, OneFull 0.90, Alignment 0.85, Ambiguous
    /// 0.60). Spec 8.7. Def: T10. Use: T10.
    pub fn confidence(case: SubtitleCase) -> f64 {
        match case {
            SubtitleCase::FlagsOrDescriptions | SubtitleCase::NoEnglish => SUBTITLE_FLAGS_CONFIDENCE,
            SubtitleCase::OneFull => SUBTITLE_ONE_FULL_CONFIDENCE,
            SubtitleCase::Alignment => SUBTITLE_ALIGNMENT_CONFIDENCE,
            SubtitleCase::Ambiguous => SUBTITLE_AMBIGUOUS_CONFIDENCE,
        }
    }

    // ------------------------------------------------------------------ the decision and the text's disagreements

    /// A kept subtitle track. Spec 8.7 ("Regular and SDH", "Forced") and 8.10 (its name and flags). Def: T10. Use: T11,
    /// T13, T16.
    #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    pub struct SubtitleTrack {
        /// The scan's stream number.
        pub stream: u32,
        /// What the track is (8.10's order).
        pub role: SubtitleRole,
        /// `tracks::subtitle_name`: "English (Forced)", "English" or "English (SDH)" (8.7), "German" and so on. A track
        /// without a language that 8.7 judges is named as an English one.
        pub name: String,
        /// True for the forced role (8.7 "Flag it forced").
        pub forced: bool,
        /// True for the SDH role (8.7 "hearing-impaired flag"; the closed-caption stream is SDH by type), and for a
        /// special or a further track that is closed captions.
        pub hearing_impaired: bool,
        /// Whether a special track is known to be a commentary, which its name then says (KP2-R5). Written only when
        /// true, so that a decision without it stays as it was.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pub commentary: bool,
        /// Always false in the SubtitleDecision; the file's default subtitle is the Layout's OutputTrack.default (8.10,
        /// `tracks::layout::default_subtitle`).
        pub default: bool,
        /// The stream's event count from 6.4 step 10, else from the file's own counts; None when neither has one.
        pub events: Option<usize>,
        /// True for the DVD closed-caption stream: the one 8.7 sets aside, and by its type a track that 8.7 does not
        /// judge, a special or a further one.
        pub closed_captions: bool,
        /// For a forced-only stream, its parent.
        pub parent: Option<u32>,
        /// How this track was decided: "flag", "description", "count", "alignment", "closed_captions", "single",
        /// "no_mark" (nothing explains it: a track in another language, or one without a count or a language among
        /// several full ones that were not all timed), "remembered", "reviewed".
        pub decided_by: String,
    }

    /// One title's subtitle decision. Spec 8.7. Def: T10. Use: T11, T13, T16, T18.
    #[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    pub struct SubtitleDecision {
        /// In the order of `place_of`, then by stream number: for each language forced, regular, SDH (8.10), and after
        /// every language the special and the further tracks.
        pub kept: Vec<SubtitleTrack>,
        /// Every subtitle stream that is not kept, with why, by stream number (8.7's first sentence).
        pub dropped: Vec<(u32, SubtitleDrop)>,
        /// Set aside (8.7): derived forced-only streams with their parents, flagged DVD streams, the closed-caption
        /// stream, the streams TheDiscDB describes as commentary (R6); each with a sentence; by stream number. Only
        /// streams that 8.7 judges.
        pub set_aside: Vec<(u32, String)>,
        /// The full English and no-language tracks (8.7 "Events"), in scan order.
        pub full: Vec<u32>,
        /// `alignment_groups` over the full tracks; one group of all of them when one was not timed.
        pub groups: Vec<Vec<u32>>,
        /// The index in `groups` of the dialogue group. When groups exist and no rule of 8.7 picks one (two largest
        /// groups of equal size included), the first group stands in for the regular and SDH roles, `dialogue_pick` is
        /// None and subtitle_ambiguous is raised; the full tracks of the other groups are then kept as regular, not
        /// dropped (D15, D20).
        pub dialogue_group: Option<usize>,
        /// Which rule picked the dialogue group.
        pub dialogue_pick: Option<DialoguePick>,
        /// Every pair of full tracks in scan order, with the larger aligned share and its band (8.7 "Alignment"). None
        /// when one of them was not timed.
        pub pairs: Vec<(u32, u32, f64, Band)>,
        /// The row of 8.7's confidence table.
        pub case: SubtitleCase,
        /// `confidence(case)`, or 1.00 when remembered or review overrides cover every English and no-language
        /// subtitle stream of the title still in the file (spec 5, 8.8).
        pub confidence: f64,
        /// partial_subtitle_dropped, subtitle_text_disagrees and subtitle_text_unread, each naming its stream, in the
        /// order raised.
        pub notes: Vec<Noted>,
        /// subtitle_ambiguous, or nothing (sorted and unique).
        pub reviews: Vec<ReviewReason>,
        /// The kept tracks that subtitle_ambiguous is raised about, ascending (the what-to-keep design, plan 3,
        /// KP3-R13): those of each doubt that is asked about, but for a track with an override, which is settled. For a
        /// doubt about tracks of the dialogue group that are all left out, the group's kept ones (KP3-E21). Empty, and
        /// not written, without that reason and in the rules from before the choices.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub in_doubt: Vec<u32>,
        /// Who made the remembered decision that was applied to a track, as `AudioDecision.remembered_by` says it for
        /// sound.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub remembered_by: Vec<(u32, By)>,
        /// The tracks that the user called a commentary, in this job's review or for an earlier rip, and that are left
        /// out for their language (`OtherLanguage`), ascending. The sheet lists them, so that the word can be taken
        /// back (the what-to-keep design, plan 3, Task 7). Empty in the rules from before the choices.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub called_commentary: Vec<u32>,
    }

    /// Whether a verdict of the text rule carries a review of its own, as `text::before_yes` reads one: present and not
    /// empty.
    fn unsure(verdict: &Decision) -> bool {
        verdict.review.as_deref().is_some_and(|review| !review.is_empty())
    }

    /// The streams where the text rule's verdict differs from the decision's, with the text's role and the kept role
    /// (None when the decision drops the stream), in stream order. A stream of `text` is compared when the decision
    /// keeps it or drops it for any reason but another language (an English or no-language stream). SetAside never
    /// differs; Keep always differs (`text::decide` writes Keep only with its own review: the text asks for a review
    /// 8.7 did not raise); Drop differs from any kept role; Regular, Sdh and Forced differ from a drop and from another
    /// kept role; and any verdict but SetAside that carries the text rule's review differs (`text::before_yes` reads a
    /// review that 8.7 does not raise as a disagreement). Spec 8.7 "Text", Open point 13, D20.
    fn disagreements(
        kept: &[SubtitleTrack],
        dropped: &BTreeMap<u32, SubtitleDrop>,
        text: &BTreeMap<u32, Decision>,
    ) -> Vec<(u32, Role, Option<SubtitleRole>)> {
        let mut out = Vec::new();
        for (&stream, verdict) in text {
            let role = kept.iter().find(|track| track.stream == stream).map(|track| track.role);
            let why = dropped.get(&stream);
            if role.is_none() && why.is_none() {
                continue;
            }
            if matches!(why, Some(SubtitleDrop::OtherLanguage)) {
                continue;
            }
            let differs = match verdict.role {
                Role::SetAside => false,
                // text::decide writes Keep only with its own review: the text asks for a review 8.7 did not raise.
                Role::Keep => true,
                Role::Drop => role.is_some(),
                Role::Regular => role != Some(SubtitleRole::Regular),
                Role::Sdh => role != Some(SubtitleRole::Sdh),
                Role::Forced => role != Some(SubtitleRole::Forced),
            } || (verdict.role != Role::SetAside && unsure(verdict));
            if differs {
                out.push((stream, verdict.role, role));
            }
        }
        out
    }

    /// 8.7 "Text": the streams where a text decision differs from the counts, for any English or no-language stream:
    /// its role (Regular, Sdh, Forced, Drop) differs from the kept role (or kept against a Drop, or dropped against a
    /// kept role). SetAside never disagrees; Keep, and any verdict carrying the text rule's review, always disagree
    /// (text::before_yes's reading: text::decide writes Keep only with its own review). Streams dropped as another
    /// language's, and streams the decision does not list, are not compared. In stream order. The public form of the
    /// rule's text check, kept for phase 2's review view. It fits only a decision made with `Answers::before_choices`:
    /// under other answers a track can stay or go by the user's choice, which is no word against the text. Def: T10.
    /// Use: T10.
    pub fn text_disagreements(decision: &SubtitleDecision, text: &BTreeMap<u32, Decision>) -> Vec<u32> {
        let dropped: BTreeMap<u32, SubtitleDrop> = decision.dropped.iter().cloned().collect();
        disagreements(&decision.kept, &dropped, text).into_iter().map(|(stream, _, _)| stream).collect()
    }

    // ------------------------------------------------------------------ the rule

    /// How a kept track was decided (`SubtitleTrack.decided_by`): by its flags (a derived forced-only stream, a DVD stream
    /// flagged forced), by TheDiscDB's description, by event counts (the one full track, a separately authored forced
    /// track, full tracks that were not all timed), by alignment (two or more full tracks), by the closed-caption type,
    /// as the one English stream, or because nothing says what it is: in another language no mark (KP2-R4), in English
    /// no count.
    const BY_FLAG: &str = "flag";
    const BY_DESCRIPTION: &str = "description";
    const BY_COUNT: &str = "count";
    const BY_ALIGNMENT: &str = "alignment";
    const BY_CLOSED_CAPTIONS: &str = "closed_captions";
    const BY_SINGLE: &str = "single";
    const BY_NO_MARK: &str = "no_mark";

    /// The set-aside sentence of a DVD stream flagged director's comments.
    const DIRECTORS_COMMENTS_LINE: &str = "DVD stream flagged director's comments (flags 1 or 2; 8.7 \"Set aside first\")";
    /// The set-aside sentence of the DVD closed-caption stream.
    const CLOSED_CAPTIONS_LINE: &str = "DVD closed-caption stream (codec CC; 8.7 \"Set aside first\")";
    /// The set-aside sentence of a counted stream TheDiscDB describes as commentary (R6, D15). It is dropped as
    /// OutsideDialogueGroup: Task 9's `SubtitleDrop` has no variant for a described drop.
    const DESCRIBED_COMMENTARY_LINE: &str = "described as commentary by TheDiscDB (R6)";

    /// The set-aside sentence of a derived forced-only stream.
    fn forced_only_line(parent: Option<u32>) -> String {
        match parent {
            Some(parent) => {
                format!("derived forced-only stream of stream {parent} (flags 4096 and 2048; 8.7 \"Set aside first\")")
            }
            None => "derived forced-only stream with no preceding stream of its language (flags 4096 and 2048; 8.7 \
                     \"Set aside first\")"
                .to_string(),
        }
    }

    /// The detail of a partial_subtitle_dropped note.
    fn partial_line(stream: u32, events: usize, largest: usize) -> String {
        format!(
            "stream {stream}: {events} events, not full (the largest English track has {largest}) and \
             {FORCED_MAX_EVENTS} or more (8.7 \"Other tracks\")"
        )
    }

    /// The event start times 6.4 step 10 gave for `stream`; none for a stream MakeMKV removed as empty (MSG:4047) or one
    /// the step did not measure.
    fn events_of<'f>(facts: &'f SubtitleFacts<'_>, stream: u32) -> &'f [f64] {
        if facts.removed.contains(&stream) {
            return &[];
        }
        facts.events.get(&stream).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Attribute 22 of `stream` (no flags when the title has no such stream).
    fn flags_of(title: &Title, stream: u32) -> Flags {
        title
            .streams
            .iter()
            .find(|candidate| candidate.number == stream)
            .map(|candidate| candidate.flags)
            .unwrap_or_default()
    }

    // ------------------------------------------------------------------ the languages and the user's answers

    /// The language of a scan stream; None for a stream without a code or with one that names no language.
    pub(crate) fn language_of(title: &Title, stream: u32) -> Option<&str> {
        let found = title.streams.iter().find(|candidate| candidate.number == stream)?;
        found.language.as_deref().filter(|code| !is_no_language(Some(code)))
    }

    /// The place of a track's language among `languages`: the chosen ones in their order; then one that is not chosen,
    /// whose track the user's word keeps; then no language, which has English's place when that is chosen, since 8.7
    /// judges both together. Two wanted tracks have the same place exactly when they count as one language.
    fn language_place(title: &Title, languages: &Languages, stream: u32) -> usize {
        let code = match language_of(title, stream) {
            Some(code) => code,
            None if languages.contains("eng") => "eng",
            None => return usize::MAX,
        };
        // The codes of all its subtitles, also of the ones left out, as for sound (KP1-E4).
        let subtitles = title.streams_of(StreamKind::Subtitles);
        let disc: Vec<&str> = subtitles.iter().filter_map(|stream| stream.language.as_deref()).collect();
        languages.place(code, &disc).unwrap_or(usize::MAX - 1)
    }

    /// Whether tracks of this role stand behind those of every language and never show by themselves (the what-to-keep
    /// design, part 9.4).
    fn stands_last(role: SubtitleRole) -> bool {
        matches!(role, SubtitleRole::Special | SubtitleRole::Further)
    }

    /// Where a kept track stands in the file: a special or a further one behind all others, then by its language
    /// (`language_place`), then by its role. `decide_subtitles` sorts by it and then by stream, `layout::layout` by it
    /// alone. The what-to-keep design, parts 9.2 and 9.4.
    pub(crate) fn place_of(title: &Title, languages: &Languages, track: &SubtitleTrack) -> (bool, usize, SubtitleRole) {
        (stands_last(track.role), language_place(title, languages, track.stream), track.role)
    }

    /// One title's subtitle tracks with what is known of them before anything is decided.
    struct Tracks<'a> {
        title: &'a Title,
        facts: &'a SubtitleFacts<'a>,
        languages: Languages,
        /// Whether any subtitles are wanted.
        wanted: bool,
        /// The user's answers for the title's tracks (`overrides_of`).
        overrides: BTreeMap<u32, (SubtitleOverride, &'static str)>,
        /// What 8.7 sets aside and counts. When English is not chosen it judges nothing, and every track is one of
        /// another language.
        aside: SetAside,
        /// TheDiscDB's word for each track it describes.
        described: BTreeMap<u32, Vec<DescriptionKind>>,
        /// The text rule's decisions, where 8.7 uses them: only where 6.4 step 10 runs (two or more English or
        /// no-language subtitle streams in the file, so that a title with one English track keeps it as "English"
        /// without the text), and not for a title with a stream step 10 did not read (design part 10.8).
        text: Option<&'a BTreeMap<u32, Decision>>,
    }

    impl<'a> Tracks<'a> {
        fn of(title: &'a Title, work: &Wanted, facts: &'a SubtitleFacts<'a>, answers: &Answers) -> Tracks<'a> {
            let languages = Languages::of_subtitles(answers, work);
            let aside = if languages.contains("eng") {
                set_aside(title)
            } else {
                let subtitles = title.streams_of(StreamKind::Subtitles);
                SetAside {
                    forced_only: Vec::new(),
                    directors_comments: Vec::new(),
                    closed_captions: None,
                    other_language: subtitles.iter().map(|stream| stream.number).collect(),
                    counted: Vec::new(),
                }
            };
            Tracks {
                title,
                facts,
                languages,
                wanted: answers.subtitle_languages != SubtitleLanguages::None,
                overrides: overrides_of(title, facts, answers),
                aside,
                described: descriptions(title, facts.discdb).1,
                text: facts.text.filter(|_| step10_runs(title, &facts.removed) && facts.unread.is_empty()),
            }
        }

        /// Whether 8.7 judges this track: an English one or one without a language, when English is chosen.
        fn judges(&self, stream: u32) -> bool {
            self.languages.contains("eng") && english_or_none(language_of(self.title, stream))
        }

        /// Whether a track is in a chosen language. One without a language is wanted with any other subtitles, since
        /// nobody can tell what it is (the what-to-keep design, part 5.2).
        fn wants(&self, stream: u32) -> bool {
            language_of(self.title, stream).map_or(self.wanted, |code| self.languages.contains(code))
        }

        fn place(&self, stream: u32) -> usize {
            language_place(self.title, &self.languages, stream)
        }

        /// Whether TheDiscDB's description of a track names this kind.
        fn says(&self, stream: u32, kind: DescriptionKind) -> bool {
            self.described.get(&stream).is_some_and(|kinds| kinds.contains(&kind))
        }

        /// Whether TheDiscDB describes a track as a commentary, and not as dialogue or SDH (R6, D15).
        fn described_commentary(&self, stream: u32) -> bool {
            self.says(stream, DescriptionKind::Commentary)
                && !self.says(stream, DescriptionKind::Dialogue)
                && !self.says(stream, DescriptionKind::Sdh)
        }

        /// Whether a DVD flags a track as director's comments (flags 1 or 2).
        fn flagged_comments(&self, stream: u32) -> bool {
            self.title.dvd_title.is_some() && directors_comments(flags_of(self.title, stream))
        }

        /// Whether a special track is known to be a commentary: by the DVD's flag, TheDiscDB, the text or the user
        /// (KP2-R5). The text's "drop" says so only with its note of a commentary (KP2-E7).
        fn is_commentary(&self, stream: u32) -> bool {
            let read = self.text.and_then(|text| text.get(&stream));
            matches!(self.overrides.get(&stream), Some((SubtitleOverride::Commentary, _)))
                || self.flagged_comments(stream)
                || self.described_commentary(stream)
                || read.is_some_and(|verdict| {
                    verdict.role == Role::Drop && verdict.note.as_deref() == Some(COMMENTARY_NOTE)
                })
        }

        /// How many events a track has: those that 6.4 step 10 measured, else those of the file's counts. None when
        /// neither says it.
        fn events(&self, stream: u32) -> Option<usize> {
            let counted = || self.facts.counts.get(&stream).copied().flatten();
            self.facts.events.get(&stream).map(Vec::len).or_else(counted)
        }

        /// The same for the rules: 0 for a stream that MakeMKV removed as empty (MSG:4047).
        fn count(&self, stream: u32) -> Option<usize> {
            if self.facts.removed.contains(&stream) { Some(0) } else { self.events(stream) }
        }

        /// Whether a track is in the file, was not measured, and the file does not say how many events it has. Such a
        /// one is never called empty (the what-to-keep design, part 5.2).
        fn uncounted(&self, stream: u32) -> bool {
            self.count(stream).is_none() && self.facts.counts.contains_key(&stream)
        }

        /// The count of a track where it can be compared with the count of another English one: not without a language,
        /// since the track can be in another one (KP4-E14).
        fn comparable(&self, stream: u32) -> Option<usize> {
            language_of(self.title, stream).and_then(|_| self.count(stream))
        }

        /// Whether a track is full where the largest one has `largest` events (8.7 "Events"). One without a count is
        /// taken as full.
        fn is_full(&self, stream: u32, largest: usize) -> bool {
            self.uncounted(stream) || is_full(self.count(stream).unwrap_or(0), largest)
        }

        /// Whether a track that 8.7 judges is known to be empty: MakeMKV removed it as empty (MSG:4047), or 6.4 step 10
        /// or the file's counts found nothing in it. One that nobody measured or counted is not known to be.
        fn known_empty(&self, stream: u32) -> bool {
            self.judges(stream) && self.count(stream) == Some(0)
        }

        /// Whether a track is closed captions by its type.
        fn captions(&self, stream: u32) -> bool {
            let found = self.title.streams.iter().find(|candidate| candidate.number == stream);
            found.is_some_and(|found| found.codec.family == Family::ClosedCaptions)
        }

        /// A kept track with the name and the flags of its role (8.7, 8.10; the what-to-keep design, part 9.4). One
        /// that 8.7 judges counts as English.
        fn track(&self, stream: u32, role: SubtitleRole, decided_by: &str) -> SubtitleTrack {
            let judged = self.judges(stream);
            let language = if judged { Some("eng") } else { language_of(self.title, stream) };
            let commentary = role == SubtitleRole::Special && self.is_commentary(stream);
            // Of the judged captions 8.7 sets the first aside and counts any other as an ordinary track.
            let by_type = !judged || stands_last(role) || self.aside.closed_captions == Some(stream);
            let closed_captions = by_type && self.captions(stream);
            let derived = flags_of(self.title, stream).derived_forced_only();
            SubtitleTrack {
                stream,
                role,
                name: subtitle_name(language, role, commentary),
                forced: role == SubtitleRole::Forced,
                hearing_impaired: role == SubtitleRole::Sdh || (stands_last(role) && closed_captions),
                commentary,
                default: false,
                events: self.events(stream),
                closed_captions,
                parent: derived.then(|| parent_of(&self.title.streams_of(StreamKind::Subtitles), stream)).flatten(),
                decided_by: decided_by.to_string(),
            }
        }

        /// How a track was decided that has no role of 8.10 and that the answers keep, `by_events` for a full one that
        /// is not one of the two of the dialogue; None for a reason with which `by_answers` keeps no track.
        fn how(&self, stream: u32, why: &SubtitleDrop, by_events: &'static str) -> Option<&'static str> {
            match why {
                SubtitleDrop::DirectorsComments | SubtitleDrop::DerivedForcedOnlyUnused => Some(BY_FLAG),
                SubtitleDrop::ExtraForced if flags_of(self.title, stream).forced_authored() => Some(BY_FLAG),
                SubtitleDrop::OutsideDialogueGroup if self.described_commentary(stream) => Some(BY_DESCRIPTION),
                SubtitleDrop::ClosedCaptionsUnused => Some(BY_CLOSED_CAPTIONS),
                SubtitleDrop::ExtraForced | SubtitleDrop::Partial => Some(BY_COUNT),
                SubtitleDrop::OutsideDialogueGroup | SubtitleDrop::ExtraDialogueTrack => Some(by_events),
                SubtitleDrop::OtherLanguage
                | SubtitleDrop::DerivedForcedOnlyEmpty
                | SubtitleDrop::NoEvents
                | SubtitleDrop::Remembered
                | SubtitleDrop::Reviewed
                | SubtitleDrop::NotThatKind
                | SubtitleDrop::PartsOnly
                | SubtitleDrop::SaidCommentary => None,
            }
        }
    }

    /// What a track is, before the answers say whether it stays (the what-to-keep design, part 5.2).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Kind {
        /// The dialogue.
        Ordinary,
        /// The dialogue for the deaf and hard of hearing.
        ForDeaf,
        /// For the parts in another language: the one that is picked.
        Parts,
        /// The same, but not the one picked.
        MoreParts,
        /// No dialogue, such as a written commentary.
        Special,
        /// One more track of the same dialogue, or a short one that fits no other kind.
        Further,
        /// Nothing is in it.
        Empty,
    }

    /// Every kind a track with something in it can turn out to be.
    const ANY_KIND: [Kind; 5] = [Kind::Ordinary, Kind::ForDeaf, Kind::Parts, Kind::Special, Kind::Further];

    impl Kind {
        fn of_role(role: SubtitleRole) -> Kind {
            match role {
                SubtitleRole::Forced => Kind::Parts,
                SubtitleRole::Regular => Kind::Ordinary,
                SubtitleRole::Sdh => Kind::ForDeaf,
                SubtitleRole::Special => Kind::Special,
                SubtitleRole::Further => Kind::Further,
            }
        }

        /// What a track is that 8.7 or its marks give no role of 8.10; None for a reason that does not say what it is.
        fn of_drop(why: &SubtitleDrop) -> Option<Kind> {
            match why {
                SubtitleDrop::DirectorsComments | SubtitleDrop::OutsideDialogueGroup | SubtitleDrop::SaidCommentary => {
                    Some(Kind::Special)
                }
                SubtitleDrop::DerivedForcedOnlyUnused | SubtitleDrop::ExtraForced => Some(Kind::MoreParts),
                SubtitleDrop::Partial | SubtitleDrop::ExtraDialogueTrack | SubtitleDrop::ClosedCaptionsUnused => {
                    Some(Kind::Further)
                }
                SubtitleDrop::DerivedForcedOnlyEmpty | SubtitleDrop::NoEvents => Some(Kind::Empty),
                SubtitleDrop::OtherLanguage
                | SubtitleDrop::Remembered
                | SubtitleDrop::Reviewed
                | SubtitleDrop::NotThatKind
                | SubtitleDrop::PartsOnly => None,
            }
        }

        /// What the text says a track can be. Its "keep" means that it cannot tell. A verdict with a review of its own
        /// leaves both kinds of dialogue open, or every kind (KP2-E9). Only the note tells the reasons for a "drop"
        /// apart: a commentary or trivia, a partial track, or one that is not English. Of that one nothing is wanted,
        /// as of an empty one, so that it is asked about when it would stay (KP2-E8).
        fn of_text(verdict: &Decision) -> &'static [Kind] {
            match verdict.role {
                Role::SetAside => &[],
                Role::Regular | Role::Sdh if unsure(verdict) => &[Kind::Ordinary, Kind::ForDeaf],
                _ if unsure(verdict) => &ANY_KIND,
                Role::Regular => &[Kind::Ordinary],
                Role::Sdh => &[Kind::ForDeaf],
                Role::Forced => &[Kind::Parts],
                Role::Keep => &ANY_KIND,
                Role::Drop => match verdict.note.as_deref() {
                    Some(COMMENTARY_NOTE) => &[Kind::Special],
                    Some(note) if note == Note::PartialSubtitleDropped.as_str() => &[Kind::Further],
                    _ => &[Kind::Empty],
                },
            }
        }

        /// Whether the answers keep this kind, in a language that has ordinary tracks and ones for the deaf.
        fn stays(self, answers: &Answers) -> bool {
            let keeps = |key| answers.keeps(key) == Some(true);
            match self {
                Kind::Ordinary => answers.subtitles_for_deaf != DeafSubtitles::ForDeaf,
                Kind::ForDeaf => answers.subtitles_for_deaf != DeafSubtitles::Ordinary,
                Kind::Parts => keeps(Key::ForeignParts),
                Kind::MoreParts => keeps(Key::ForeignParts) && keeps(Key::FurtherSubtitles),
                Kind::Special => keeps(Key::SpecialSubtitles),
                Kind::Further => keeps(Key::FurtherSubtitles),
                Kind::Empty => false,
            }
        }
    }

    /// Whether the answers keep all of these kinds or none, so that a doubt between them changes nothing (the
    /// what-to-keep design, part 9.3).
    fn treated_alike(kinds: &[Kind], answers: &Answers) -> bool {
        let kept = kinds.iter().filter(|kind| kind.stays(answers)).count();
        kept == 0 || kept == kinds.len()
    }

    /// What the counts say of the tracks of one language that no mark explains (`unmarked`), for those that they name
    /// (KP4-R5): the first short one is for the parts in another language, any other known not to be full is a further
    /// one, and the longer of exactly two full ones is for the deaf. The tracks that TheDiscDB calls dialogue
    /// (`described`) only help to tell what is full. Nothing for a track without a measure and a count, and nothing for
    /// tracks without a language, since two of them can be in two.
    fn by_counts(tracks: &Tracks<'_>, unmarked: &[u32], described: &[u32]) -> BTreeMap<u32, SubtitleRole> {
        if unmarked.iter().any(|&stream| language_of(tracks.title, stream).is_none()) {
            return BTreeMap::new();
        }
        let largest = unmarked.iter().chain(described).filter_map(|&stream| tracks.count(stream)).max().unwrap_or(0);
        let (full, others): (Vec<u32>, Vec<u32>) =
            unmarked.iter().copied().partition(|&stream| tracks.is_full(stream, largest));
        let not_full = others.iter().copied().filter(|&stream| tracks.count(stream).is_some());
        let mut named: BTreeMap<u32, SubtitleRole> =
            not_full.map(|stream| (stream, SubtitleRole::Further)).collect();
        let is_short = |count: usize| (1..FORCED_MAX_EVENTS).contains(&count);
        let parts = others.into_iter().find(|&stream| tracks.count(stream).is_some_and(is_short));
        named.extend(parts.map(|stream| (stream, SubtitleRole::Forced)));
        let for_deaf = match full.as_slice() {
            &[a, b] => match (tracks.count(a), tracks.count(b)) {
                (Some(of_a), Some(of_b)) if of_a != of_b => Some(if of_a > of_b { a } else { b }),
                _ => None,
            },
            _ => None,
        };
        named.extend(for_deaf.map(|stream| (stream, SubtitleRole::Sdh)));
        named
    }

    /// What the tracks `marked` are, which are in chosen languages and which 8.7 does not judge. Only the marks of the
    /// disc and TheDiscDB's descriptions speak here; the text is not read (KO-2, KP2-R4). Each track gets a role of
    /// 8.10 in `kept` or a reason in `dropped`, as 8.7 gives them to the tracks it judges. For each language what fits
    /// first counts. A track that no mark explains joins the `unconfirmed` ones, which stay under every answer; the
    /// counts only name it (`by_counts`), and not where a mark names another track so. The one for the parts in another
    /// language would show by itself, so where the answers leave those out it is a further one (KP4-E12).
    fn by_marks(
        tracks: &Tracks<'_>,
        answers: &Answers,
        marked: &[u32],
        kept: &mut Vec<SubtitleTrack>,
        dropped: &mut BTreeMap<u32, SubtitleDrop>,
        unconfirmed: &mut Vec<u32>,
    ) {
        let mut languages: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
        for &stream in marked {
            languages.entry(tracks.place(stream)).or_default().push(stream);
        }
        let derived = |stream: u32| flags_of(tracks.title, stream).derived_forced_only();
        for streams in languages.into_values() {
            // For the parts in another language, for the deaf by TheDiscDB's word, and the other closed captions.
            let (mut parts, mut sdh, mut captions) = (Vec::new(), Vec::new(), Vec::new());
            // The dialogue by TheDiscDB's word, and the tracks that no mark explains.
            let (mut dialogue, mut unmarked) = (Vec::new(), Vec::new());
            for stream in streams {
                if tracks.facts.removed.contains(&stream) {
                    let made = derived(stream);
                    let why = if made { SubtitleDrop::DerivedForcedOnlyEmpty } else { SubtitleDrop::NoEvents };
                    dropped.insert(stream, why);
                } else if tracks.flagged_comments(stream) {
                    dropped.insert(stream, SubtitleDrop::DirectorsComments);
                } else if tracks.described_commentary(stream) {
                    dropped.insert(stream, SubtitleDrop::OutsideDialogueGroup);
                } else if flags_of(tracks.title, stream).has(Flags::FORCED) {
                    parts.push(stream);
                } else if tracks.says(stream, DescriptionKind::Sdh) {
                    sdh.push(stream);
                } else if tracks.captions(stream) {
                    captions.push(stream);
                } else if tracks.says(stream, DescriptionKind::Dialogue) {
                    dialogue.push(stream);
                } else {
                    unmarked.push(stream);
                }
            }
            let named = by_counts(tracks, &unmarked, &[&dialogue[..], &sdh[..]].concat());
            let can_be_forced = parts.is_empty() && Kind::Parts.stays(answers);
            let can_be_sdh = sdh.is_empty() && captions.is_empty();
            for &stream in &unmarked {
                let role = match named.get(&stream).copied().unwrap_or(SubtitleRole::Regular) {
                    SubtitleRole::Forced if !can_be_forced => SubtitleRole::Further,
                    SubtitleRole::Sdh if !can_be_sdh => SubtitleRole::Regular,
                    role => role,
                };
                let by = if role == SubtitleRole::Regular { BY_NO_MARK } else { BY_COUNT };
                kept.push(tracks.track(stream, role, by));
            }
            unconfirmed.extend(unmarked);
            kept.extend(dialogue.into_iter().map(|stream| tracks.track(stream, SubtitleRole::Regular, BY_DESCRIPTION)));
            // One that MakeMKV made from another track goes before one that is only flagged.
            let picked = parts.iter().copied().find(|&stream| derived(stream)).or(parts.first().copied());
            for stream in parts {
                if Some(stream) == picked {
                    kept.push(tracks.track(stream, SubtitleRole::Forced, BY_FLAG));
                } else if derived(stream) {
                    dropped.insert(stream, SubtitleDrop::DerivedForcedOnlyUnused);
                } else {
                    dropped.insert(stream, SubtitleDrop::ExtraForced);
                }
            }
            for stream in captions {
                if sdh.is_empty() {
                    kept.push(tracks.track(stream, SubtitleRole::Sdh, BY_CLOSED_CAPTIONS));
                } else {
                    dropped.insert(stream, SubtitleDrop::ClosedCaptionsUnused);
                }
            }
            kept.extend(sdh.into_iter().map(|stream| tracks.track(stream, SubtitleRole::Sdh, BY_DESCRIPTION)));
        }
    }

    /// The tracks in `kept` that stay with every answer about their kind: an ordinary one and one for the deaf without
    /// a track of the other kind in their language, and one that nothing confirms as what it is called (`unconfirmed`).
    /// A track known to be empty does not count as one of the other kind (KP2-E10), and neither does one that the user
    /// drops, calls a commentary or keeps in another role (KP2-E16), nor one that only its count calls for the deaf.
    fn stay_either_way(tracks: &Tracks<'_>, kept: &[SubtitleTrack], unconfirmed: &[u32]) -> BTreeSet<u32> {
        let left_in_its_role = |track: &SubtitleTrack| match tracks.overrides.get(&track.stream) {
            Some((SubtitleOverride::Keep { role }, _)) => *role == track.role,
            Some(_) => false,
            None => true,
        };
        let languages_with = |role: SubtitleRole| -> BTreeSet<usize> {
            let by_its_count = |track: &SubtitleTrack| role == SubtitleRole::Sdh && unconfirmed.contains(&track.stream);
            kept.iter()
                .filter(|track| track.role == role && !tracks.known_empty(track.stream) && left_in_its_role(track))
                .filter(|track| !by_its_count(track))
                .map(|track| tracks.place(track.stream))
                .collect()
        };
        let ordinary = languages_with(SubtitleRole::Regular);
        let for_deaf = languages_with(SubtitleRole::Sdh);
        let stays = |track: &&SubtitleTrack| {
            let language = tracks.place(track.stream);
            let alone = match track.role {
                SubtitleRole::Regular => !for_deaf.contains(&language),
                SubtitleRole::Sdh => !ordinary.contains(&language),
                _ => false,
            };
            alone || unconfirmed.contains(&track.stream)
        };
        kept.iter().filter(stays).map(|track| track.stream).collect()
    }

    /// The second step, once it is known what every track is: the answers say which ones stay (the what-to-keep design,
    /// parts 5.2 and 9.4). A track without a role of 8.10 (`dropped`) stays as a special or a further one, or keeps its
    /// reason. One of `kept` goes when its kind is left out, but not the ones that `stay_either_way` names. A partial
    /// track that stays loses its note. `by_events` says how 8.7 decided on a full track. With
    /// `Answers::before_choices` nothing changes.
    fn by_answers(
        tracks: &Tracks<'_>,
        answers: &Answers,
        unconfirmed: &[u32],
        by_events: &dyn Fn(u32) -> &'static str,
        kept: &mut Vec<SubtitleTrack>,
        dropped: &mut BTreeMap<u32, SubtitleDrop>,
        notes: &mut Vec<Noted>,
    ) {
        let mut added = Vec::new();
        for (&stream, why) in dropped.iter_mut() {
            let by = tracks.how(stream, why, by_events(stream));
            let (Some(kind), Some(by)) = (Kind::of_drop(why), by) else { continue };
            if kind.stays(answers) {
                let role = if kind == Kind::Special { SubtitleRole::Special } else { SubtitleRole::Further };
                added.push(tracks.track(stream, role, by));
            } else if kind == Kind::MoreParts && !Kind::Parts.stays(answers) {
                *why = SubtitleDrop::PartsOnly;
            }
        }
        let either_way = stay_either_way(tracks, kept, unconfirmed);
        kept.retain(|track| {
            let stays = either_way.contains(&track.stream) || Kind::of_role(track.role).stays(answers);
            if !stays {
                let parts = track.role == SubtitleRole::Forced;
                dropped.insert(track.stream, if parts { SubtitleDrop::PartsOnly } else { SubtitleDrop::NotThatKind });
            }
            stays
        });
        for track in added {
            dropped.remove(&track.stream);
            notes.retain(|noted| (noted.note, noted.stream) != (Note::PartialSubtitleDropped, Some(track.stream)));
            kept.push(track);
        }
    }

    /// A track that a dialogue group gives a role, and how that was decided.
    type Picked = (u32, &'static str);

    /// The ordinary track of a dialogue group that was not timed, and the one for the deaf, where the counts alone do
    /// not say it: TheDiscDB calls a track the dialogue, or one has no count to compare (KP4-E14). None where they do.
    /// TheDiscDB's word goes first. Then one without a language stands behind every one that says it is English, since
    /// nobody read it (KP4-E15); beside an English one for the deaf alone it is not the ordinary one, so that the
    /// English one shows. Then the fewest events are ordinary, but a short track stands behind one without a count to
    /// compare. Without a description only a track with more events than the ordinary one is for the deaf.
    fn without_times(tracks: &Tracks<'_>, group: &[u32]) -> Option<(Option<Picked>, Option<Picked>)> {
        let says_sdh = |stream: u32| tracks.says(stream, DescriptionKind::Sdh);
        let says_dialogue = |stream: u32| tracks.says(stream, DescriptionKind::Dialogue) && !says_sdh(stream);
        let some_unknown = group.iter().any(|&stream| tracks.comparable(stream).is_none());
        if !some_unknown && !group.iter().any(|&stream| says_dialogue(stream)) {
            return None;
        }
        let nameless = |stream: u32| language_of(tracks.title, stream).is_none();
        let most = |stream: &u32| (tracks.comparable(*stream), std::cmp::Reverse(*stream));
        let described = group.iter().copied().filter(|&stream| says_sdh(stream)).max_by_key(most);
        let others: Vec<u32> = group.iter().copied().filter(|&stream| Some(stream) != described).collect();
        let place = |stream: &u32| {
            let count = tracks.comparable(*stream);
            let behind = match count {
                Some(count) if some_unknown && count < FORCED_MAX_EVENTS => 2,
                Some(_) => 0,
                None => 1,
            };
            (says_sdh(*stream), !says_dialogue(*stream), nameless(*stream), behind, count, *stream)
        };
        let regular = others.iter().copied().min_by_key(place)?;
        let described_pick = described.map(|stream| (stream, BY_DESCRIPTION));
        if nameless(regular) && !says_dialogue(regular) && described.is_some_and(|stream| !nameless(stream)) {
            return Some((None, described_pick));
        }
        let fewest = tracks.comparable(regular);
        let longer = |stream: &u32| {
            fewest.is_some() && tracks.comparable(*stream) > fewest && !says_dialogue(*stream)
        };
        let by = match fewest {
            _ if says_dialogue(regular) || (described.is_some() && !says_sdh(regular)) => BY_DESCRIPTION,
            Some(_) => BY_COUNT,
            None => BY_NO_MARK,
        };
        let by_count = || others.iter().copied().filter(longer).max_by_key(most).map(|stream| (stream, BY_COUNT));
        Some((Some((regular, by)), described_pick.or_else(by_count)))
    }

    // ------------------------------------------------------------------ the decision

    /// Spec 8.7 in full, in order: `set_aside`; a counted stream in the file that TheDiscDB describes as commentary
    /// (not as dialogue or SDH) is set aside and dropped (OutsideDialogueGroup; R6, D15); events from `facts.events`;
    /// full = `is_full` against the largest English track's events (a stream flagged forced, 4096 without 2048, is
    /// never full: its flag makes it a forced source); `alignment_groups` over the full tracks with the three bands (a
    /// Between pair raises subtitle_ambiguous); `dialogue_group` with the parents of forced-only streams that have
    /// events and `tracks::audio::descriptions` (None, two largest groups of equal size included, raises
    /// subtitle_ambiguous, and the first group stands in for the regular and SDH roles); regular and SDH (up to two:
    /// more events is SDH, a description saying SDH overrides; the closed-caption stream is SDH when the group has
    /// none; more than two gives subtitle_ambiguous, and a track described SDH is one of the two kept); full tracks
    /// outside a picked group dropped (OutsideDialogueGroup; with no pick, or with a Between band against a track of
    /// the picked group, they are kept as regular under the review, never dropped unconfirmed or by position); forced
    /// (first: a forced-only stream with events whose parent is the regular track, then the SDH track's; then a DVD
    /// stream flagged forced; then a separately authored track that is not full with fewer than FORCED_MAX_EVENTS
    /// events); other not-full tracks with FORCED_MAX_EVENTS or more events dropped with partial_subtitle_dropped,
    /// those with no events dropped NoEvents; `text_disagreements` (subtitle_ambiguous and one subtitle_text_disagrees
    /// note per stream), only where 6.4 step 10 runs (`step10_runs`: the text rule's decisions are used only when the
    /// file holds two or more English or no-language subtitle streams, 8.7 "Text"; otherwise `facts.text` is ignored);
    /// then one subtitle_text_unread note per stream of `facts.unread`, with no review, the text being compared only
    /// when `facts.unread` is empty (design part 10.8); the confidence case; remembered then review overrides applied
    /// last (decided_by "remembered" or "reviewed"; `overrides_of` says which streams they count for), with confidence
    /// lookup::REMEMBERED_CONFIDENCE (1.00) and subtitle_ambiguous cleared when every English and no-language
    /// subtitle stream of the title still in the file (not in facts.removed) has an override (other-language streams
    /// are dropped by 8.7's first sentence; the case unchanged). A title with one English stream and no events keeps
    /// it as Regular "English" (row 14 (b) fallback), case OneFull; when that stream is
    /// flagged forced (4096 without 2048) it is kept as Forced by its flag, case FlagsOrDescriptions.
    ///
    /// Where 6.4 step 10 measured nothing, a stream's events are those of the file's counts (`facts.counts`; the
    /// what-to-keep design, part 10.2), and a stream there without a count is taken as full and never as empty. When
    /// one of two or more full tracks was not timed, no pair is compared and all of them are one dialogue group
    /// (KP4-R4): the fewest events are regular, the most SDH, the others further tracks. Where TheDiscDB calls one the
    /// dialogue, or one has no count or no language, `without_times` says which is which: the described one is regular,
    /// one without a language is regular only where the group has no English one, and one without a count only where
    /// no English one with 150 events or more is. Neither is SDH but by its description. Since a commentary could be
    /// among them, such a group is a doubt.
    ///
    /// Where the spec leaves a choice (Task 10's list): `set_aside`'s five lists say which stream is which; a counted
    /// stream TheDiscDB describes as commentary is set aside and dropped; a stream MakeMKV removed (`facts.removed`)
    /// has no events and is not kept; with groups but no pick (two equal largest groups included) the first group
    /// stands in for the regular and SDH roles under subtitle_ambiguous and the other groups' full tracks are kept as
    /// regular, and so is a full track in the in-between band with a track of a picked group; two dialogue tracks with
    /// equal event counts raise subtitle_ambiguous (the first in scan order is regular); a description saying SDH makes
    /// a one-track group SDH and keeps its track among the two of a larger group; every forced source needs at least
    /// one event but the one English stream in the file flagged forced; a not-full track that is not the forced track
    /// is dropped as NoEvents with no events and as ExtraForced with fewer than FORCED_MAX_EVENTS. Spec 8.7, D15, D20,
    /// R5, R6. Def: T10, T5-2. Use: T13, T16, T18, T5-15.
    ///
    /// The answers (the what-to-keep design, parts 5.2 and 9.2 to 9.4). 8.7 judges the English tracks and those without
    /// a language when English is chosen, and says what each one is. After its text comparison `by_marks` says the same
    /// of the tracks in the other chosen languages, `by_answers` decides which of all these tracks stay, and the
    /// overrides come last, for a track in any language (`by_override`). A doubt of 8.7 raises subtitle_ambiguous only
    /// when the answers keep some of the kinds in doubt and leave out others (`treated_alike`), and not when the
    /// overrides settle it (KP3-E14): when at least one of its tracks has one and no kept or unmeasured track of it is
    /// without. The same said of the dialogue group settles a doubt about tracks of it that are all left out. Without
    /// an answer of this job, a remembered file made under the same answers settles every doubt, and the confidence is
    /// the remembered one, also with a track that has no override (`facts.settled`, KP3-E23). The case follows the
    /// doubts that are left.
    /// `Answers::before_choices` always raises it, and changes nothing of the above. The case and the confidence speak
    /// of the judged tracks alone. The settings hold the limits of the timing.
    pub fn decide_subtitles(
        title: &Title,
        work: &Wanted,
        facts: &SubtitleFacts<'_>,
        answers: &Answers,
        settings: &Settings,
    ) -> SubtitleDecision {
        let tracks = Tracks::of(title, work, facts, answers);
        let aside = &tracks.aside;
        // The streams that 8.7 judges: the English and no-language ones (Task 9's `english_or_none`, the one copy), or
        // none when English is not chosen.
        let judged: BTreeSet<u32> = title
            .streams_of(StreamKind::Subtitles)
            .iter()
            .map(|stream| stream.number)
            .filter(|&stream| tracks.judges(stream))
            .collect();
        let mut dropped: BTreeMap<u32, SubtitleDrop> = BTreeMap::new();
        let mut aside_lines: Vec<(u32, String)> = Vec::new();
        // The kinds that each doubt leaves open, and the tracks it is about; whether it is asked about is settled once,
        // below.
        let mut doubts: Vec<(Vec<Kind>, Vec<u32>)> = Vec::new();
        let mut notes: Vec<Noted> = Vec::new();

        // 8.7's first sentence: every stream in a language that is not chosen is dropped, forced-only ones included.
        // Those of the other chosen languages wait for `by_marks`.
        let (marked, unwanted): (Vec<u32>, Vec<u32>) =
            aside.other_language.iter().copied().partition(|&stream| tracks.wants(stream));
        for stream in unwanted {
            dropped.insert(stream, SubtitleDrop::OtherLanguage);
        }
        // "Set aside first": a DVD stream flagged director's comments (flags 1 or 2) is dropped.
        for &stream in &aside.directors_comments {
            dropped.insert(stream, SubtitleDrop::DirectorsComments);
            aside_lines.push((stream, DIRECTORS_COMMENTS_LINE.to_string()));
        }
        // "Set aside first": the derived forced-only streams with their parents, and the closed-caption stream.
        let forced_only: &[(u32, Option<u32>)] = &aside.forced_only;
        for &(stream, parent) in forced_only {
            aside_lines.push((stream, forced_only_line(parent)));
        }
        let closed_captions = aside.closed_captions;
        if let Some(stream) = closed_captions {
            aside_lines.push((stream, CLOSED_CAPTIONS_LINE.to_string()));
        }
        let counted: &[u32] = &aside.counted;
        // The counted streams still in the file: MakeMKV removes an empty stream and says so (MSG:4047, 6.2 step 7).
        let present: Vec<u32> = counted.iter().copied().filter(|stream| !facts.removed.contains(stream)).collect();
        // R6 and D15: a counted stream in the file that TheDiscDB describes as commentary (and not as dialogue or SDH)
        // is confirmed commentary. It takes no part in alignment or grouping and is dropped, whatever its count.
        let commentary: Vec<u32> =
            present.iter().copied().filter(|&stream| tracks.described_commentary(stream)).collect();
        for &stream in &commentary {
            dropped.insert(stream, SubtitleDrop::OutsideDialogueGroup);
            aside_lines.push((stream, DESCRIBED_COMMENTARY_LINE.to_string()));
        }
        // The streams in the file left to judge by counts, flags and timing.
        let left_to_judge: Vec<u32> = present.iter().copied().filter(|stream| !commentary.contains(stream)).collect();

        // "Events": a track is full with at least 10% as many events as the largest English track. A stream described as
        // commentary is set aside above, and set-aside streams take no part in counting (8.7 "Set aside first"), so it
        // never sets the largest.
        let count = |stream: u32| tracks.count(stream).unwrap_or(0);
        // A track without a count has events all the same.
        let has_events = |stream: u32| count(stream) > 0 || tracks.uncounted(stream);
        let largest = counted
            .iter()
            .filter(|stream| !commentary.contains(stream))
            .map(|&stream| count(stream))
            .max()
            .unwrap_or(0);
        // A stream flagged forced (4096 without 2048) is never full: its flag makes it a forced source ("Forced"; the
        // confidence table's first row lets flags decide), so it never joins a dialogue group. Nor is a stream
        // described as commentary.
        let full: Vec<u32> = counted
            .iter()
            .copied()
            .filter(|&stream| {
                !commentary.contains(&stream)
                    && !flags_of(title, stream).forced_authored()
                    && tracks.is_full(stream, largest)
            })
            .collect();

        // "Alignment": every pair of full tracks with its band; a pair in between is a doubt. Without the times of each
        // of them no pair is compared: they are one group, in which any track could be another one than its count says.
        let timed = full.len() < 2 || full.iter().all(|stream| facts.events.contains_key(stream));
        let mut pairs: Vec<(u32, u32, f64, Band)> = Vec::new();
        let compared: &[u32] = if timed { &full } else { &[] };
        for (at, &a) in compared.iter().enumerate() {
            for &b in &compared[at + 1..] {
                let (share, which) = band(events_of(facts, a), events_of(facts, b), settings);
                pairs.push((a, b, share, which));
            }
        }
        let full_events: Vec<(u32, &[f64])> = full.iter().map(|&stream| (stream, events_of(facts, stream))).collect();
        let (groups, between) =
            if timed { alignment_groups(&full_events, settings) } else { (vec![full.clone()], false) };
        let undecided = || vec![Kind::Ordinary, Kind::ForDeaf, Kind::Special, Kind::Further];
        if !timed {
            doubts.push((undecided(), full.clone()));
        }
        if between {
            let of_pair = |&(a, b, _, which): &(u32, u32, f64, Band)| (which == Band::Between).then_some([a, b]);
            doubts.push((undecided(), pairs.iter().filter_map(of_pair).flatten().collect()));
        }

        // "Dialogue group": with groups and no pick, a doubt, and the first group stands in for the regular and SDH
        // roles.
        let forced_parents: Vec<u32> = forced_only
            .iter()
            .filter(|(stream, _)| has_events(*stream))
            .filter_map(|(_, parent)| *parent)
            .collect();
        // Task 9's dialogue_group picks nothing when two or more groups tie for the largest size (D15): no pick.
        let (dialogue_index, dialogue_pick) = match dialogue_group(&groups, &forced_parents, &tracks.described) {
            Some((index, pick)) => (Some(index), Some(pick)),
            None if !groups.is_empty() => {
                doubts.push((undecided(), full.clone()));
                (Some(0), None)
            }
            None => (None, None),
        };
        let mut group: Vec<u32> = dialogue_index.map(|index| groups[index].clone()).unwrap_or_default();
        group.sort_unstable();

        // "Regular and SDH": up to two tracks of the group, the regular and the SDH track (R5, D20). More than two are
        // a doubt and give one of each: as SDH a track a TheDiscDB description calls SDH ("A TheDiscDB
        // description saying SDH overrides the count"), the one with the most events among them, else the track with the
        // most events; as regular, of the rest, the track with the fewest events ("fewer events means regular"), an
        // undescribed track before one described as SDH, so two described-SDH tracks are never kept while an undescribed
        // one exists (ties by scan order). The others are dropped. In a group that was not timed a description, or a
        // track without a count to compare, can go before the counts (`without_times`).
        let says_sdh = |stream: u32| tracks.says(stream, DescriptionKind::Sdh);
        let picked = if timed { None } else { without_times(&tracks, &group) };
        let mut chosen = group.clone();
        if chosen.len() > 2 {
            doubts.push((vec![Kind::Ordinary, Kind::ForDeaf, Kind::Further], group.clone()));
        }
        if let Some((regular_pick, sdh_pick)) = picked {
            chosen = [regular_pick, sdh_pick].into_iter().flatten().map(|(stream, _)| stream).collect();
        } else if chosen.len() > 2 {
            let described_sdh: Vec<u32> = chosen.iter().copied().filter(|&stream| says_sdh(stream)).collect();
            let candidates = if described_sdh.is_empty() { &chosen } else { &described_sdh };
            let most = |stream: &u32| (count(*stream), std::cmp::Reverse(*stream));
            let sdh_pick = candidates.iter().copied().max_by_key(most);
            let regular_pick = chosen
                .iter()
                .copied()
                .filter(|&stream| Some(stream) != sdh_pick)
                .min_by_key(|&stream| (says_sdh(stream), count(stream), stream));
            let keep: BTreeSet<u32> = sdh_pick.into_iter().chain(regular_pick).collect();
            chosen.retain(|stream| keep.contains(stream));
        }
        for &stream in &group {
            if !chosen.contains(&stream) {
                dropped.insert(stream, SubtitleDrop::ExtraDialogueTrack);
            }
        }
        // The only track left to judge was not chosen by its count. One that was measured keeps "count", which the
        // rules from before the choices write.
        let by_events_rule = |stream: u32| match full.len() {
            2.. if timed => BY_ALIGNMENT,
            2.. if tracks.comparable(stream).is_none() => BY_NO_MARK,
            _ if tracks.uncounted(stream) => BY_SINGLE,
            _ if left_to_judge == [stream] && !facts.events.contains_key(&stream) => BY_SINGLE,
            _ => BY_COUNT,
        };
        let mut regular: Option<Picked> = picked.and_then(|(regular_pick, _)| regular_pick);
        let mut sdh: Option<Picked> = picked.and_then(|(_, sdh_pick)| sdh_pick);
        match chosen.as_slice() {
            _ if picked.is_some() => {}
            [one] => {
                if says_sdh(*one) {
                    sdh = Some((*one, BY_DESCRIPTION));
                } else {
                    regular = Some((*one, by_events_rule(*one)));
                }
            }
            [a, b] => match (says_sdh(*a), says_sdh(*b)) {
                (true, false) => {
                    sdh = Some((*a, BY_DESCRIPTION));
                    regular = Some((*b, BY_DESCRIPTION));
                }
                (false, true) => {
                    sdh = Some((*b, BY_DESCRIPTION));
                    regular = Some((*a, BY_DESCRIPTION));
                }
                _ => {
                    if count(*a) == count(*b) {
                        doubts.push((vec![Kind::Ordinary, Kind::ForDeaf], vec![*a, *b]));
                    }
                    let (fewer, more) = if count(*b) >= count(*a) { (*a, *b) } else { (*b, *a) };
                    regular = Some((fewer, by_events_rule(fewer)));
                    sdh = Some((more, by_events_rule(more)));
                }
            },
            _ => {}
        }
        // Section 17 row 14 (b)'s fallback: one English stream and no events (6.4 step 10 is skipped) is kept as
        // "English", unless it is flagged forced (4096 without 2048): its flag makes it the forced track, below. Two or
        // more streams in the file and no full track leave no group, which is a doubt. A judged track in the file that
        // nobody measured looks empty here, unless the file's counts name it. Then "empty" is one of the kinds in
        // doubt, so that lazymkv always asks: English subtitles could be lost.
        let is_unmeasured = |stream: &u32| tracks.count(*stream).is_none() && !tracks.uncounted(*stream);
        if groups.is_empty() {
            match left_to_judge.as_slice() {
                [only] if count(*only) == 0 && !flags_of(title, *only).forced_authored() => {
                    regular = Some((*only, BY_SINGLE))
                }
                [] | [_] => {}
                _ => {
                    let unmeasured = judged.iter().any(is_unmeasured);
                    let kinds = ANY_KIND.into_iter().chain(unmeasured.then_some(Kind::Empty)).collect();
                    doubts.push((kinds, left_to_judge.clone()));
                }
            }
        }

        // "Commentary or trivia": a full track outside the dialogue group is dropped (R6). With no pick there is no
        // dialogue group to be outside of and nothing confirms the track as commentary: it is kept as regular under the
        // doubt already noted (D20: an unconfirmed one is kept and reviewed; D15: never decided by position). The
        // same holds with a pick for a track whose band with a track of the group is Between: 8.7 calls that pair
        // undecided, which is a doubt already. Only a track Different from every track of a picked group is dropped.
        let mut unconfirmed: Vec<u32> = Vec::new();
        for &stream in &full {
            if group.contains(&stream) {
                continue;
            }
            let between_group = pairs.iter().any(|&(a, b, _, which)| {
                which == Band::Between && ((a == stream && group.contains(&b)) || (b == stream && group.contains(&a)))
            });
            if dialogue_pick.is_none() || between_group {
                unconfirmed.push(stream);
            } else {
                dropped.insert(stream, SubtitleDrop::OutsideDialogueGroup);
            }
        }
        // The closed-caption stream is SDH by type, kept when the dialogue group has no SDH track.
        let mut kept_closed_captions = None;
        if let Some(stream) = closed_captions {
            if sdh.is_none() {
                kept_closed_captions = Some(stream);
            } else {
                dropped.insert(stream, SubtitleDrop::ClosedCaptionsUnused);
            }
        }

        // "Forced": at most one, in the spec's order; every source needs at least one event but the lone stream
        // flagged forced below.
        let regular_stream = regular.map(|(stream, _)| stream);
        let sdh_stream = sdh.map(|(stream, _)| stream);
        let mut forced: Option<(u32, &'static str)> = None;
        for dialogue in [regular_stream, sdh_stream].into_iter().flatten() {
            if forced.is_none() {
                forced = forced_only
                    .iter()
                    .find(|(stream, parent)| *parent == Some(dialogue) && has_events(*stream))
                    .map(|&(stream, _)| (stream, BY_FLAG));
            }
        }
        let rest: Vec<u32> = counted
            .iter()
            .copied()
            .filter(|stream| {
                !full.contains(stream)
                    && Some(*stream) != regular_stream
                    && Some(*stream) != sdh_stream
                    && !dropped.contains_key(stream)
            })
            .collect();
        // A stream flagged forced needs events, unless it is the only English stream in the file left to judge (6.4
        // step 10 does not run for one English stream, and a stream flagged forced is never full, so there is no
        // group): its flag alone makes it forced.
        if forced.is_none() {
            forced = rest
                .iter()
                .copied()
                .find(|&stream| {
                    flags_of(title, stream).forced_authored()
                        && (has_events(stream) || (groups.is_empty() && left_to_judge == [stream]))
                })
                .map(|stream| (stream, BY_FLAG));
        }
        if forced.is_none() {
            forced = rest
                .iter()
                .copied()
                .find(|&stream| count(stream) > 0 && count(stream) < FORCED_MAX_EVENTS)
                .map(|stream| (stream, BY_COUNT));
        }
        let forced_stream = forced.map(|(stream, _)| stream);
        // "Other tracks": not full with FORCED_MAX_EVENTS events or more, dropped with partial_subtitle_dropped; a stream
        // with no events (MakeMKV removed it, or 6.4 step 10 measured nothing) is dropped NoEvents; the other shorter
        // ones that are not the forced track, and one flagged forced without a count, are dropped as extra forced
        // candidates.
        for &stream in &rest {
            if Some(stream) == forced_stream {
                continue;
            }
            if count(stream) >= FORCED_MAX_EVENTS {
                dropped.insert(stream, SubtitleDrop::Partial);
                notes.push(Noted {
                    note: Note::PartialSubtitleDropped,
                    stream: Some(stream),
                    detail: partial_line(stream, count(stream), largest),
                });
            } else if !has_events(stream) {
                dropped.insert(stream, SubtitleDrop::NoEvents);
            } else {
                dropped.insert(stream, SubtitleDrop::ExtraForced);
            }
        }
        for &(stream, _) in forced_only {
            if Some(stream) != forced_stream {
                let why = if has_events(stream) {
                    SubtitleDrop::DerivedForcedOnlyUnused
                } else {
                    SubtitleDrop::DerivedForcedOnlyEmpty
                };
                dropped.insert(stream, why);
            }
        }

        let mut kept: Vec<SubtitleTrack> = Vec::new();
        if let Some((stream, by)) = forced {
            kept.push(tracks.track(stream, SubtitleRole::Forced, by));
        }
        if let Some((stream, by)) = regular {
            kept.push(tracks.track(stream, SubtitleRole::Regular, by));
        }
        if let Some((stream, by)) = sdh {
            kept.push(tracks.track(stream, SubtitleRole::Sdh, by));
        }
        for &stream in &unconfirmed {
            kept.push(tracks.track(stream, SubtitleRole::Regular, BY_ALIGNMENT));
        }
        if let Some(stream) = kept_closed_captions {
            kept.push(tracks.track(stream, SubtitleRole::Sdh, BY_CLOSED_CAPTIONS));
        }

        // 8.7 "Text": where the text's verdict differs from the counts and timing, a doubt between the two and one
        // subtitle_text_disagrees note per stream; the text never changes a role, a drop or a flag (D20). A stream with
        // an override (spec 5 and 11; applied last, below) is the owner's decision, so the text is not compared on it.
        let overrides = &tracks.overrides;
        if let Some(text) = tracks.text {
            let either_way = stay_either_way(&tracks, &kept, &unconfirmed);
            for (stream, read, role) in disagreements(&kept, &dropped, text) {
                if overrides.contains_key(&stream) {
                    continue;
                }
                let timed = role.map(Kind::of_role).or_else(|| dropped.get(&stream).and_then(Kind::of_drop));
                let by_text = Kind::of_text(&text[&stream]);
                let mut kinds: Vec<Kind> = timed.into_iter().chain(by_text.iter().copied()).collect();
                // Not English by its text, but the track stays whichever kind of dialogue is wanted. The answers keep
                // one of the two kinds at least, so that with both it is always asked about (KP2-E8).
                if kinds.contains(&Kind::Empty) && either_way.contains(&stream) {
                    kinds.extend([Kind::Ordinary, Kind::ForDeaf]);
                }
                // A track that stays whichever kind of dialogue it is has no doubt between the two (KP2-E22). The rules
                // from before the choices ask.
                let only_its_kind = kinds.iter().all(|kind| matches!(kind, Kind::Ordinary | Kind::ForDeaf));
                if answers.before_choices || !(only_its_kind && either_way.contains(&stream)) {
                    doubts.push((kinds, vec![stream]));
                }
                notes.push(Noted {
                    note: Note::SubtitleTextDisagrees,
                    stream: Some(stream),
                    detail: text_line(stream, read, role),
                });
            }
        }

        // Design part 10.8: one subtitle_text_unread note per stream step 10 did not read; no review.
        for (&stream, reason) in &facts.unread {
            notes.push(Noted { note: Note::SubtitleTextUnread, stream: Some(stream), detail: unread_detail(stream, reason) });
        }

        // For the confidence table, before the answers leave out a kind: whether every counted stream is kept by its
        // flag or its description, or dropped by its description.
        let by_flags_or_descriptions = present.iter().all(|stream| {
            commentary.contains(stream)
                || kept.iter().any(|kept_track| {
                    kept_track.stream == *stream && matches!(kept_track.decided_by.as_str(), BY_FLAG | BY_DESCRIPTION)
                })
        });

        by_marks(&tracks, answers, &marked, &mut kept, &mut dropped, &mut unconfirmed);
        by_answers(&tracks, answers, &unconfirmed, &by_events_rule, &mut kept, &mut dropped, &mut notes);

        // The overrides, last (decided_by "remembered" or "reviewed"): a drop replaces the rule's outcome, a keep sets
        // the role (a forced-only stream keeps its parent), and the word "commentary" does the one or the other as the
        // answers say (`by_override`). When they cover every English and no-language subtitle stream still in the file
        // the confidence is 1.00 and the review they answer is settled (8.8). In the rules from before the choices the
        // case stays the rule's all the same. For chosen answers it follows the doubts that are left, below. A stream
        // MakeMKV removed (facts.removed) is not in the file, and the owner's Override tracks choose among the file's
        // tracks, so coverage never waits for it. A file that settles the title covers it too (KP3-E23). But an answer
        // of this job can bring back a track that has no entry in the file, so then the doubts are judged below.
        let in_file: Vec<u32> = judged.iter().copied().filter(|stream| !facts.removed.contains(stream)).collect();
        let settled = settled_by_file(facts);
        let covered =
            !in_file.is_empty() && (settled || in_file.iter().all(|stream| overrides.contains_key(stream)));
        let remembered_by = marks_of(title, facts, answers, overrides);
        let mut called_commentary = Vec::new();
        for (&stream, (action, by)) in overrides {
            // A remembered entry that only the rules made.
            let by_rules = remembered_by.contains(&(stream, By::Rules));
            kept.retain(|kept_track| kept_track.stream != stream);
            notes.retain(|noted| noted.stream != Some(stream));
            match by_override(&tracks, answers, stream, action, by) {
                Ok(role) => {
                    dropped.remove(&stream);
                    kept.push(tracks.track(stream, role, by));
                }
                Err(why) => {
                    if why == SubtitleDrop::OtherLanguage && !by_rules {
                        called_commentary.push(stream);
                    }
                    let own = dropped.remove(&stream);
                    let own = own.filter(|own| *by == BY_REMEMBERED && own_reason_stands(own, &why, by_rules));
                    dropped.insert(stream, own.unwrap_or(why));
                }
            }
        }

        // A doubt is asked about when some answer to it changes what is kept (the what-to-keep design, part 9.3), and
        // when neither the file nor the overrides settle it. A track that the answers leave out for its kind has no
        // override in the next rip (KP2-E16), so it keeps no doubt open (KP3-E14). A doubt about such tracks alone, as
        // the text can cast one, is settled with their dialogue group. A track that nobody measured and that has no
        // count could hold subtitles that would be lost, so of the overrides only its own settles it. The rules from
        // before the choices always ask.
        let has_override = |stream: &u32| overrides.contains_key(stream);
        let is_kept = |stream: &u32| kept.iter().any(|kept_track| kept_track.stream == *stream);
        let is_open = |stream: &u32| !has_override(stream) && (is_kept(stream) || tracks.count(*stream).is_none());
        let decided_on = |streams: &[u32]| streams.iter().any(has_override) && !streams.iter().any(is_open);
        let left_out_of_group =
            |streams: &[u32]| streams.iter().all(|stream| group.contains(stream) && !is_kept(stream));
        let is_settled =
            |streams: &[u32]| decided_on(streams) || (left_out_of_group(streams) && decided_on(&group));
        doubts.retain(|(kinds, streams)| {
            answers.before_choices || !(settled || treated_alike(kinds, answers) || is_settled(streams))
        });
        let asked = !doubts.is_empty();

        // The confidence table: a review first; then nothing left to count (no English stream at all, or flags
        // decided); then every counted stream decided by its flag or its description; then the number of full tracks.
        let case = if asked {
            SubtitleCase::Ambiguous
        } else if present.is_empty() {
            if judged.is_empty() {
                SubtitleCase::NoEnglish
            } else {
                SubtitleCase::FlagsOrDescriptions
            }
        } else if by_flags_or_descriptions {
            SubtitleCase::FlagsOrDescriptions
        } else if full.len() >= 2 {
            SubtitleCase::Alignment
        } else {
            SubtitleCase::OneFull
        };
        let reviews = if asked && !covered { vec![ReviewReason::SubtitleAmbiguous] } else { Vec::new() };
        // What is asked about: the kept tracks of those doubts, but not one the user has settled. For a doubt about
        // tracks of the dialogue group that are all left out, those of the group, whose approval settles it (KP3-E21).
        let about = |(_, streams): &(Vec<Kind>, Vec<u32>)| {
            if left_out_of_group(streams) { group.clone() } else { streams.clone() }
        };
        let doubted: BTreeSet<u32> = doubts.iter().flat_map(about).collect();
        let is_asked = |stream: &u32| !answers.before_choices && is_kept(stream) && is_open(stream);
        let in_doubt = doubted.into_iter().filter(is_asked).collect();
        let value = if covered { REMEMBERED_CONFIDENCE } else { confidence(case) };

        kept.sort_by_key(|kept_track| (place_of(title, &tracks.languages, kept_track), kept_track.stream));
        aside_lines.sort_by_key(|(stream, _)| *stream);
        SubtitleDecision {
            kept,
            dropped: dropped.into_iter().collect(),
            set_aside: aside_lines,
            full,
            groups,
            dialogue_group: dialogue_index,
            dialogue_pick,
            pairs,
            case,
            confidence: value,
            notes,
            reviews,
            in_doubt,
            remembered_by,
            called_commentary,
        }
    }

    /// The detail of a subtitle_text_disagrees note: what the text reads and what the counts and timing decided.
    fn text_line(stream: u32, read: Role, kept: Option<SubtitleRole>) -> String {
        let counts = match kept {
            Some(role) => format!("keep it as {}", role.as_str()),
            None => "drop it".to_string(),
        };
        format!("stream {stream}: the text reads {}, the counts {counts} (8.7 \"Text\")", read.as_str())
    }

    /// The detail of a subtitle_text_unread note (design part 10.8): `stream {stream} was not read: {reason}`, a fact
    /// with no subtitle text. Def: T5-2. Use: T5-2, T5-15.
    pub fn unread_detail(stream: u32, reason: &str) -> String {
        format!("stream {stream} was not read: {reason}")
    }

    /// `decided_by` of a track a remembered decision keeps (spec 5), and of one the owner's Override tracks keeps (spec 11).
    const BY_REMEMBERED: &str = "remembered";
    const BY_REVIEWED: &str = "reviewed";

    /// The overrides of the title's subtitle streams, by scan stream: the remembered ones (spec 5, matched by stream
    /// signature through `remembered::apply_subtitles`), then the owner's (spec 11), which replace a remembered one on
    /// the same stream; each with the `decided_by` it gives. An override naming a stream that is not one of the title's
    /// subtitle streams is ignored. One for a track in any language counts, chosen or not (KP2-R3); in the rules from
    /// before the choices only one for an English track or one without a language, since 8.7's first sentence drops
    /// every other.
    fn overrides_of(
        title: &Title,
        facts: &SubtitleFacts<'_>,
        answers: &Answers,
    ) -> BTreeMap<u32, (SubtitleOverride, &'static str)> {
        let counts: BTreeSet<u32> = title
            .streams_of(StreamKind::Subtitles)
            .iter()
            .filter(|stream| !answers.before_choices || english_or_none(stream.language.as_deref()))
            .map(|stream| stream.number)
            .collect();
        let mut out = BTreeMap::new();
        if let Some(entries) = facts.remembered {
            for (stream, action) in apply_subtitles(entries, &title.streams) {
                if counts.contains(&stream) {
                    out.insert(stream, (action.clone(), BY_REMEMBERED));
                }
            }
        }
        if let Some(reviewed) = facts.reviewed {
            for (stream, action) in reviewed {
                if counts.contains(stream) {
                    out.insert(*stream, (action.clone(), BY_REVIEWED));
                }
            }
        }
        out
    }

    /// Whether an earlier rip's file settles the title's subtitles, since this job's review says nothing of them
    /// (KP3-E23).
    fn settled_by_file(facts: &SubtitleFacts<'_>) -> bool {
        facts.settled && facts.reviewed.is_none_or(BTreeMap::is_empty)
    }

    /// The tracks that the pass of the subtitles would judge and that the user has not settled, in scan order: those in
    /// English or without a language that are in the file and have no word. None where the file of an earlier rip
    /// settles them. They are asked about when the pass was due and has no result (KP4-R7; `keep::MissingPass`).
    pub fn unsettled(title: &Title, facts: &SubtitleFacts<'_>, answers: &Answers) -> Vec<u32> {
        if settled_by_file(facts) {
            return Vec::new();
        }
        let words = overrides_of(title, facts, answers);
        let is_open = |stream: &&Stream| {
            english_or_none(stream.language.as_deref())
                && !facts.removed.contains(&stream.number)
                && !words.contains_key(&stream.number)
        };
        title.streams_of(StreamKind::Subtitles).into_iter().filter(is_open).map(|stream| stream.number).collect()
    }

    /// The marks of the remembered entries that count, by stream (`SubtitleDecision.remembered_by`).
    fn marks_of(
        title: &Title,
        facts: &SubtitleFacts<'_>,
        answers: &Answers,
        overrides: &BTreeMap<u32, (SubtitleOverride, &'static str)>,
    ) -> Vec<(u32, By)> {
        let entries = facts.remembered.filter(|_| !answers.before_choices).unwrap_or_default();
        let counts = |stream: &u32| matches!(overrides.get(stream), Some((_, BY_REMEMBERED)));
        subtitle_marks(entries, &title.streams).into_iter().filter(|(stream, _)| counts(stream)).collect()
    }

    /// Whether a track that a remembered entry leaves out for `why` keeps `own`, the reason the rules have in this rip
    /// (the what-to-keep design, plan 3, Task 7). It does where the rules made the entry (`by_rules`), since the user
    /// said nothing, and where the user approved a commentary that the disc, TheDiscDB or its timing shows to be one:
    /// then the sheet names that and not the user's word. Neither occurs in the rules from before the choices.
    fn own_reason_stands(own: &SubtitleDrop, why: &SubtitleDrop, by_rules: bool) -> bool {
        let shows_it = matches!(own, SubtitleDrop::DirectorsComments | SubtitleDrop::OutsideDialogueGroup);
        by_rules || (*why == SubtitleDrop::SaidCommentary && shows_it)
    }

    /// What an override makes of a track: the role it stays in, or why it is left out. "Keep" and "drop" count as they
    /// are. "Commentary" only says what the track is, so the answers for the languages and for special subtitles say
    /// whether it stays (KP2-R3); in the rules from before the choices it drops as "drop" does.
    fn by_override(
        tracks: &Tracks<'_>,
        answers: &Answers,
        stream: u32,
        action: &SubtitleOverride,
        by: &str,
    ) -> Result<SubtitleRole, SubtitleDrop> {
        match action {
            SubtitleOverride::Keep { role } => Ok(*role),
            SubtitleOverride::Commentary if !answers.before_choices => {
                if !tracks.wants(stream) {
                    Err(SubtitleDrop::OtherLanguage)
                } else if Kind::Special.stays(answers) {
                    Ok(SubtitleRole::Special)
                } else {
                    Err(SubtitleDrop::SaidCommentary)
                }
            }
            SubtitleOverride::Drop | SubtitleOverride::Commentary => {
                Err(if by == BY_REMEMBERED { SubtitleDrop::Remembered } else { SubtitleDrop::Reviewed })
            }
        }
    }
}

#[cfg(test)]
mod tests;
