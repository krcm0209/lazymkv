//! The audio track rule of design spec 8.6: which audio streams of a title are kept (steps 1 and 2), how each
//! language's tracks are ranked and guarded (steps 3 and 4), their order and flags (step 5), the notes and review
//! reasons of step 6, and how the content rule's verdicts reach the decision ("Content", D15, D21, RP7). Step 1's
//! TheDiscDB descriptions come through `align_descriptions` and `descriptions`, which Tasks 9 and 10 reuse for
//! subtitles. D13's exact duplicates are found by packet MD5 (6.4 step 10a). Which languages are kept, their order,
//! which track of a language ranks first, whether the others stay beside it and what is asked come from the user's
//! answers (`keep::Answers`; the what-to-keep design, parts 5.1, 6, 9.2 and 9.3), of which `Answers::before_choices`
//! holds D9's two settings; `AudioDrop::choice` names the choice behind each reason. A kept track that is not the
//! film's own sound carries what it is (`AudioTrack.kind`; the same design, part 9.4). Spec 5's remembered decisions
//! and spec 11's review overrides fix what they cover. A menu map's confirmed commentary or audio description says what
//! its track is, whatever the content rule's verdict, and the answer for that kind whether the track stays (menu maps
//! design 5.4a, MR-1, MR-3, MR-4; the owner's rulings of 2026-11-24, MA-1 to MA-3 of the menu-alone plan). Written from
//! the spec (RP20): `rank_key` and `guards` are the product's copy of steps 3 and 4 over scan facts, beside the
//! Python-exact `audio::reference` that the content rule's goldens use. Used by Tasks 9, 11, 13 and 16.

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use crate::audio::rule::Verdict;
use crate::codec::{channel_layout, object_audio, tier, Codec, ObjectAudio, Tier};
use crate::disc::{Flags, Stream, StreamKind, Title};
use crate::keep::{own_language, Answers, FirstTrack, Governs, KeepOrLeave, Key, Languages, SoundTracks};
use crate::lang::{is_english, is_no_language, norm_lang, Wanted};
use crate::lookup::discdb::{DiscDbTitle, DiscDbTrack};
use crate::lookup::{description_kinds, DescriptionKind, REMEMBERED_CONFIDENCE};
use crate::menu::AudioRole;
use crate::remembered::{apply_audio, audio_marks, AudioOverride, AudioOverrideEntry, By};
use crate::review::{sorted_unique, Note, Noted, ReviewReason};
use crate::tracks::SoundKind;

/// Facts the file phase measured for one title, keyed by SCAN stream number (the dev crate and phase 2 map file tracks
/// back through verify::stream_of_track). At planning time it is `AudioFacts::default()`: no MD5, no profile, no
/// verdict, no menu confirmation. Spec 8.6, 6.4 steps 9 and 10a, menu maps design 5.4a. Def: T8. Use: T13, T16.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioFacts<'a> {
    /// 6.4 step 10a: the packet MD5 of every audio stream (D13). Empty at planning time.
    pub md5: BTreeMap<u32, String>,
    /// 6.4 step 9: ffprobe's profile per audio stream ("DTS-HD MA", "DTS-HD MA + DTS:X"; the Atmos spelling is
    /// unverified). Empty at planning time (8.3: the ffprobe criterion is skipped).
    pub ffprobe_profile: BTreeMap<u32, String>,
    /// TheDiscDB's title when it reconciles (8.6 step 1's descriptions).
    pub discdb: Option<&'a DiscDbTitle>,
    /// The content rule's verdict (`audio::rule::Verdict`) per candidate stream (from audio::rule::results, mapped to
    /// scan streams).
    pub verdicts: BTreeMap<u32, Verdict>,
    /// Whether D21's veto held for the title.
    pub veto_holds: bool,
    /// The scan stream the verdicts were measured against: the level folder's `main=` stream
    /// (audio::reference::programme_reference in phase 0's harness) mapped to a scan stream; None when there are no
    /// verdicts.
    pub verdict_reference: Option<u32>,
    /// The remembered overrides of this title (spec 5): the `RememberedTitle.audio` of the remembered title
    /// `remembered::matched_titles` matched to this scan title.
    pub remembered: Option<&'a [AudioOverrideEntry]>,
    /// The owner's Override tracks for this title (spec 11), by scan stream; they win over remembered ones.
    pub reviewed: Option<&'a BTreeMap<u32, AudioOverride>>,
    /// A menu map's confirmed roles (menu maps design 5.4a, MR-1), by scan stream: a commentary or an audio
    /// description here drops its stream, or marks it when the answers keep that kind, whatever the content rule's
    /// verdict (`decide_audio`; the owner's rulings of 2026-11-24, MA-1). Empty without a map, and then the decision is
    /// the one without the menu.
    pub menu: BTreeMap<u32, MenuConfirmation>,
    /// The scan stream plain Play selects, as the map's `roles` block places it (MR-17), or None when it is not known.
    /// On a title without a programme reference the menu drops and marks nothing unless this stream is known and kept
    /// (engine menu maps design 13.1, EO-3). Not read without confirmations.
    pub menu_play: Option<u32>,
}

/// A menu map's confirmation of one scan stream (design 5.4a, MR-1): the role, the choices that carry it and their
/// shown labels. A commentary or an audio description confirmed here is dropped on the menu's word alone (MA-1), or
/// marked when the answers keep that kind, under `decide_audio`'s guards: not when the menu also confirms the programme
/// reference (EO-11), not on a title without a reference unless Play's stream is known and kept (EO-3), and not when it
/// would leave no audio or move the reference (MA-2, MR-4, EO-5). The labels are the wording the note `menu_dropped`
/// quotes (EO-2).
#[derive(Clone, Debug, PartialEq)]
pub struct MenuConfirmation {
    /// What the menu calls the stream.
    pub role: AudioRole,
    /// The map's choices that label the stream with that role, as the map names them.
    pub choices: Vec<String>,
    /// The shown labels of `choices`, in the same order (engine menu maps design part 12, EO-2).
    pub labels: Vec<String>,
}

/// Why an audio stream was dropped, in spec 8.6 step 1's bullet order (D13, RP7, spec 5 and 11 overrides), then the
/// menu's drop (menu maps design 5.4a, MR-1, MR-3, MR-4, MA-1, MA-2), then the two reasons of the what-to-keep design
/// (part 5.1); written with its reason under "why" (`{"why": "flagged", "flags": 1}`). `choice` names the choice behind
/// it. Def: T8. Use: T13, T16.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "why")]
pub enum AudioDrop {
    /// Flag 2048: a stream MakeMKV derived from another (the AC-3 or DTS core of a lossless track), when simpler copies
    /// are left out or that other track is not kept (KP1-R5).
    Derived,
    /// Flags 1, 2 or 4 (director's comments, alternate director's comments, visually impaired); `flags` holds the
    /// ones of the three that are set and whose answer leaves the track out.
    Flagged {
        /// The set bits among 1, 2 and 4 that leave it out.
        flags: u32,
    },
    /// Flag 512: secondary (picture-in-picture) audio.
    Secondary,
    /// D13: the same packet MD5 as the earlier stream `of`, the copy that is kept.
    Duplicate {
        /// The scan stream kept.
        of: u32,
    },
    /// TheDiscDB describes it as a commentary, an audio description, an isolated score or a music-and-effects track
    /// (8.1, D14), its track list aligning uniquely.
    Described {
        /// The first of those kinds the description names whose answer leaves the track out.
        kind: DescriptionKind,
    },
    /// A language that is not among the chosen ones (R4; `keep::Languages`).
    UnwantedLanguage,
    /// A remembered decision drops it (spec 5); in the rules from before the choices also one that marks it as
    /// commentary (`SaidCommentary`).
    Remembered,
    /// The owner's Override tracks drops it (spec 11); in the rules from before the choices also when it marks it as
    /// commentary (`SaidCommentary`).
    Reviewed,
    /// The disc's menu confirms it as a commentary or an audio description, whatever the content rule's verdict on it
    /// (menu maps design 5.4a, MR-1; the owner's rulings of 2026-11-24, MA-1); written `{"why": "menu", "role":
    /// "commentary"}`.
    Menu {
        /// The menu's role: commentary or audio_description.
        role: AudioRole,
    },
    /// Not the first programme track of its language, while one track for each language is kept (`sound_tracks`).
    NotFirst,
    /// The user said that it is a commentary, and commentaries are left out.
    SaidCommentary,
}

impl AudioDrop {
    /// The user's choices behind this reason, or why it is no matter of taste. The what-to-keep design, part 5.1.
    pub fn choice(&self) -> Governs {
        match self {
            AudioDrop::Derived => Governs::Choice(&[Key::SimplerCopy]),
            // Bits 1 and 2 are commentaries, bit 4 is sound for blind viewers; at least one of the three is set.
            AudioDrop::Flagged { flags } => {
                let commentary = flags & (Flags::DIRECTORS_COMMENTS | Flags::ALT_DIRECTORS_COMMENTS) != 0;
                match (commentary, flags & Flags::VISUALLY_IMPAIRED != 0) {
                    (true, true) => Governs::Choice(&[Key::Commentaries, Key::SoundForBlind]),
                    (false, true) => Governs::Choice(&[Key::SoundForBlind]),
                    (true, false) | (false, false) => Governs::Choice(&[Key::Commentaries]),
                }
            }
            AudioDrop::Secondary => Governs::Choice(&[Key::PictureInPicture]),
            AudioDrop::Duplicate { .. } => Governs::Choice(&[Key::SameTrackTwice]),
            AudioDrop::Described { kind } => match kind {
                DescriptionKind::Commentary => Governs::Choice(&[Key::Commentaries]),
                DescriptionKind::AudioDescription => Governs::Choice(&[Key::SoundForBlind]),
                DescriptionKind::IsolatedScore | DescriptionKind::MusicAndEffects => Governs::Choice(&[Key::MusicOnly]),
                DescriptionKind::Sdh | DescriptionKind::Dialogue => {
                    Governs::Fact("no sound track is left out for this description")
                }
            },
            AudioDrop::UnwantedLanguage => Governs::Choice(&[Key::SoundLanguages]),
            AudioDrop::Remembered => Governs::Fact("the user's word for this very disc, from an earlier rip of it"),
            AudioDrop::Reviewed => Governs::Fact("the user's word for this very disc, from its review"),
            AudioDrop::Menu { role } => match role {
                AudioRole::Commentary => Governs::Choice(&[Key::Commentaries]),
                AudioRole::AudioDescription => Governs::Choice(&[Key::SoundForBlind]),
                AudioRole::Programme => Governs::Fact("no sound track is left out for this role"),
            },
            AudioDrop::NotFirst => Governs::Choice(&[Key::SoundTracks]),
            AudioDrop::SaidCommentary => Governs::Choice(&[Key::Commentaries]),
        }
    }
}

/// What became of a menu confirmation in `decide_audio` (menu maps design 5.4a, MR-1, MR-3, MR-4, MR-11; MA-1 to MA-3
/// of the menu-alone plan; engine menu maps design part 13, EO-3, EO-5, EO-11). `Reference`, `NotKept` and `Overridden`
/// are checked in this order (`menu_outcome`), the first that holds being the outcome, but a reference the user said
/// "keep" to is `Overridden`, and a track that only has the reference's packets is `Reference` only when the user gave
/// it no word (KP1-E18); a confirmation none of them holds for is a candidate, whatever the content rule's verdict
/// (MA-1). The candidates of a title are refused together, the first that holds: every one is `ReferenceDisputed` when
/// a confirmation of the title is `Reference` (EO-11); `NoReference` when the title has no programme reference and
/// Play's stream is not known, not kept or itself a candidate (EO-3, Ruling FR-1); `WouldLeaveNone` when dropping one
/// would leave none of the film's own sound (MA-2); `ReferenceWouldChange` when the reference would move without them
/// (MR-4). Else each is `Dropped` or `Marked`, as the answer for the kind the menu names says (the what-to-keep design,
/// part 5.1).
/// Def: menu-role Task 4, menu-alone Task 1, engine menu maps Task 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuOutcome {
    /// The stream is dropped as `AudioDrop::Menu`.
    Dropped,
    /// The stream is kept as the kind the menu names, since the answer keeps that kind (the what-to-keep design, part
    /// 5.1); one that is something else as well is called by the first of its kinds (KP1-R7). Never in the rules from
    /// before the choices, which leave out both kinds.
    Marked,
    /// The stream is not among the kept tracks: step 1 dropped it, by the user's word too, the title has no such audio
    /// stream, or it is a simpler copy whose track did not stay.
    NotKept,
    /// A remembered or owner's Keep override wins over the menu (MR-3), and so does the word "commentary" on a track
    /// that is kept as one (KP1-R4).
    Overridden,
    /// The stream is the decision's programme reference, which the menu never drops or marks, also where it is left out
    /// for its language; or, for chosen answers, it has the same packets as the reference (KP1-E16) and the user gave
    /// it no word (KP1-E18). The note `menu_reference_conflict` says so, and the job is held with
    /// audio_reference_unclear (EO-5) where the reference can change what is kept (KP1-R10) or a kind the menu names is
    /// left out (KP1-E17).
    Reference,
    /// The menu also confirms the title's programme reference as a commentary or an audio description, so no
    /// candidate of the title is dropped or marked (EO-11).
    ReferenceDisputed,
    /// The title has no programme reference and Play's stream is not known, not kept or itself a candidate, so none is
    /// dropped or marked (EO-3, Ruling FR-1).
    NoReference,
    /// Without the confirmed streams the programme reference would be another one, so none is dropped or marked (MR-4);
    /// the note `menu_reference_conflict` says so, and the job is held as for `Reference` (EO-5).
    ReferenceWouldChange,
    /// Dropping the confirmed streams would leave none of the film's own sound, so none is dropped or marked (MA-2),
    /// and the job is held with no_wanted_audio. In the rules from before the choices it can no longer be reached: with
    /// a reference the reference stays, being never a candidate, and without one `NoReference` refuses first unless
    /// Play's stream is a kept track that is no candidate (Ruling FR-1). For chosen answers it can: their reference may
    /// be in a language that is left out.
    WouldLeaveNone,
}

/// A menu confirmation as the decision lists it (MR-11): the stream, the role, the choices that carry it and its
/// outcome; no content verdict, which no longer decides the outcome (MA-3). Def: menu-role Task 4, menu-alone Task 1.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MenuApplied {
    /// The scan stream.
    pub stream: u32,
    /// The menu's role.
    pub role: AudioRole,
    /// The map's choices that carry the role.
    pub choices: Vec<String>,
    /// What became of the confirmation.
    pub outcome: MenuOutcome,
}

/// Which language group a kept track belongs to (8.6 "Languages"; KP1-R2 for `Other`); the derived order is Original,
/// English, Other, NoLanguage. The tracks are ordered by `keep::Languages`, not by the group. Def: T8. Use: T11, T13.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LangGroup {
    /// The work's original language when it is not English (R4).
    Original,
    /// English (attribute 3 "eng" or "en").
    English,
    /// Another chosen language (the what-to-keep design, part 9.2).
    Other,
    /// No language code, or a code that names none ("und"): kept and placed last (8.6 "Languages", step 5). A track an
    /// override keeps in a language that is none of the above stands here too.
    NoLanguage,
}

impl LangGroup {
    /// Every group, in the derived order. Spec 8.6 step 5.
    pub const ALL: [LangGroup; 4] = [LangGroup::Original, LangGroup::English, LangGroup::Other, LangGroup::NoLanguage];

    /// "original", "english", "other" or "no_language", the string serde writes. Spec 8.6 step 5.
    pub fn as_str(self) -> &'static str {
        match self {
            LangGroup::Original => "original",
            LangGroup::English => "english",
            LangGroup::Other => "other",
            LangGroup::NoLanguage => "no_language",
        }
    }
}

impl FromStr for LangGroup {
    type Err = String;

    /// Only the `as_str` spellings; otherwise Err `"<text>" is not a language group (spec 8.6 step 5)`.
    fn from_str(text: &str) -> Result<LangGroup, String> {
        LangGroup::ALL
            .into_iter()
            .find(|group| group.as_str() == text)
            .ok_or_else(|| format!("\"{text}\" is not a language group (spec 8.6 step 5)"))
    }
}

/// A kept audio track with everything 8.6 and 8.10 need. Def: T8. Use: T11, T13, T16.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AudioTrack {
    /// The scan stream number.
    pub stream: u32,
    /// Attribute 3 lower-cased (None when absent).
    pub language: Option<String>,
    /// The language group (8.6 "Languages").
    pub group: LangGroup,
    /// `codec::codec` of attributes 5, 6 and 7: the rank (8.6 steps 3 and 4) reads it.
    pub codec: Codec,
    /// `disc::Stream.file_codec`: the codec the rip's file holds (attribute 41 when present, an LPCM stream written as
    /// FLAC being FLAC), which 8.10's name uses.
    pub file_codec: Codec,
    /// Attribute 14 (0 when absent).
    pub channels: u32,
    /// `codec::tier` of the family and the bit rate (8.6 step 3.2); None for an unknown codec.
    pub tier: Option<Tier>,
    /// From ffprobe's profile, else the scan's attribute 7.
    pub object: Option<ObjectAudio>,
    /// Attribute 18, the bit depth.
    pub sample_size: Option<u32>,
    /// Attribute 17, the sample rate.
    pub sample_rate: Option<u32>,
    /// `codec::bitrate_kbps` of attribute 13.
    pub bitrate_kbps: Option<u32>,
    /// Lowest disc position among the language's surviving streams (8.6 "Position": computed after step 1's drops);
    /// never a track with a `kind`, which does not count there.
    pub first_of_language: bool,
    /// 8.10: "<display of the file codec> [Atmos|DTS:X] <layout>", for example "TrueHD Atmos 7.1", or "FLAC 5.1" for an
    /// LPCM stream the rip writes as FLAC. After what the track is, for one with a `kind` that is no simpler copy:
    /// "Commentary (Dolby Digital 2.0)" (the what-to-keep design, part 9.4).
    pub name: String,
    /// The default flag (8.6 step 5: the very first track); never on a track with a `kind` (KP1-R6).
    pub default: bool,
    /// The original flag (8.6 step 5: the original-language tracks; for an English work the English ones); never on a
    /// track with a `kind` (KP1-R6).
    pub original: bool,
    /// What the track is when it is not the film's own sound (the what-to-keep design, part 9.4); None, and not
    /// written, for the film's own sound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SoundKind>,
}

/// Track confidence for audio (8.6: "0.95, because nothing is dropped on a guess"). Def: T8. Use: T13.
pub const AUDIO_CONFIDENCE: f64 = 0.95;
/// Guard G1's line (8.6 step 4): a lossy track at this rate or less never comes before a lossless one (a fixed value of
/// spec 14). Def: T8. Use: T8.
pub const G1_MAX_KBPS: u32 = 256;

/// How TheDiscDB's track list aligned with the scan's streams (8.6 step 1). Def: T8. Use: T8, T10, T16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    /// Against the title's full stream list.
    Full,
    /// Against the list without derived streams (flag 2048).
    WithoutDerived,
}

impl Alignment {
    /// Both alignments, in the order step 1 tries them. Spec 8.6 step 1.
    pub const ALL: [Alignment; 2] = [Alignment::Full, Alignment::WithoutDerived];

    /// "full" or "without_derived", the string serde writes. Spec 8.6 step 1.
    pub fn as_str(self) -> &'static str {
        match self {
            Alignment::Full => "full",
            Alignment::WithoutDerived => "without_derived",
        }
    }
}

impl FromStr for Alignment {
    type Err = String;

    /// Only the `as_str` spellings; otherwise Err `"<text>" is not an alignment (spec 8.6 step 1)`.
    fn from_str(text: &str) -> Result<Alignment, String> {
        Alignment::ALL
            .into_iter()
            .find(|alignment| alignment.as_str() == text)
            .ok_or_else(|| format!("\"{text}\" is not an alignment (spec 8.6 step 1)"))
    }
}

/// The audio decision of one title (spec 8.6, 6.4 step 11). Def: T8. Use: T11, T13, T16.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AudioDecision {
    /// In final order (8.6 step 5), flags set: the film's own sound, then the tracks with a `kind`, each simpler copy
    /// right after its track (the what-to-keep design, part 9.4).
    pub kept: Vec<AudioTrack>,
    /// Every dropped audio stream with its reason, in scan order; a menu drop (`AudioDrop::Menu`) among them.
    pub dropped: Vec<(u32, AudioDrop)>,
    /// The programme reference (8.6 "Content"), the track that others are measured against, as `reference` gives it:
    /// one in the film's own language, or the one that stands in for it while nobody knows that language (KP4-R2), else
    /// one in a chosen language; None without any (no-language tracks are never the reference). It can be a track that
    /// is left out; in the rules from before the choices it is one of the kept tracks (KP1-R3).
    pub reference: Option<u32>,
    /// `facts.verdict_reference`, copied so the document shows what the verdicts were measured against.
    pub verdict_reference: Option<u32>,
    /// The notes of 8.6 step 6, D9 and RP7, in the order raised.
    pub notes: Vec<Noted>,
    /// Sorted and unique (`review::sorted_unique`).
    pub reviews: Vec<ReviewReason>,
    /// AUDIO_CONFIDENCE, or 1.00 when every audio stream has a remembered or review override.
    pub confidence: f64,
    /// How TheDiscDB's track list aligned; None when it did not align uniquely (descriptions unused) or there is no
    /// record.
    pub description_alignment: Option<Alignment>,
    /// Every menu confirmation of a commentary or an audio description, ascending stream, with its outcome (menu maps
    /// design 5.4a, MR-11); empty, and not written, without one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub menu: Vec<MenuApplied>,
    /// The kept tracks that commentary_detected is raised about, ascending (the what-to-keep design, plan 3, KP3-R13);
    /// empty, and not written, without that reason and in the rules from before the choices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub in_doubt: Vec<u32>,
    /// Who made the remembered decision that was applied to a track (the mark of its entry), ascending. A track whose
    /// entry has no mark is not in it, nor one that an answer of this job decides. Empty, and not written, in the rules
    /// from before the choices. The what-to-keep design, part 9.1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remembered_by: Vec<(u32, By)>,
    /// Whether the disc's menu alone raised audio_reference_unclear, and nothing that was measured did, so that the
    /// sheet says what the menu says (KP4-E22). Left out when not. In the rules from before the choices it never is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub doubted_by_menu: bool,
}

/// A TheDiscDB track and a scan stream agree on kind, language (`norm_lang` of both; video compares none), codec
/// (attribute 7 against the track's `name`) and, for audio, channels.
fn same_track(track: &DiscDbTrack, stream: &Stream) -> bool {
    if track.kind() != Some(stream.kind) {
        return false;
    }
    if stream.kind != StreamKind::Video
        && norm_lang(track.language_code.as_deref()) != norm_lang(stream.language.as_deref())
    {
        return false;
    }
    if track.name.as_deref().unwrap_or("") != stream.codec_long {
        return false;
    }
    stream.kind != StreamKind::Audio || track.channels() == stream.channels
}

/// The track list aligns with the stream list completely: equal lengths and every pair the same track.
fn aligns(tracks: &[&DiscDbTrack], streams: &[&Stream]) -> bool {
    tracks.len() == streams.len() && tracks.iter().zip(streams).all(|(track, stream)| same_track(track, stream))
}

/// Scan stream number to TheDiscDB track index, pair by pair.
fn pairs(tracks: &[&DiscDbTrack], streams: &[&Stream]) -> BTreeMap<u32, u32> {
    streams.iter().zip(tracks).map(|(stream, track)| (stream.number, track.index)).collect()
}

/// Spec 8.6 step 1: TheDiscDB's whole track list (every kind, index order) against the title's whole stream list (scan
/// order), pairwise on kind (`DiscDbTrack::kind`), language (`norm_lang` of `language_code` against `norm_lang` of
/// attribute 3; video compares no language), codec as attribute 7 (`Stream.codec_long == DiscDbTrack.name`) and
/// channels (`DiscDbTrack::channels` against attribute 14, audio only); tried on all streams and on the streams without
/// flag 2048; Some only when exactly one of the two aligns completely. A title without derived streams has one list,
/// tried once (`Full` when it aligns); an empty track list never aligns. The map is scan stream number to TheDiscDB
/// track index. Def: T8. Use: T8.
pub fn align_descriptions(title: &Title, discdb: &DiscDbTitle) -> Option<(Alignment, BTreeMap<u32, u32>)> {
    let mut tracks: Vec<&DiscDbTrack> = discdb.tracks.iter().collect();
    tracks.sort_by_key(|track| track.index);
    if tracks.is_empty() {
        return None;
    }
    let full: Vec<&Stream> = title.streams.iter().collect();
    let without: Vec<&Stream> = title.streams.iter().filter(|stream| !stream.flags.has(Flags::DERIVED)).collect();
    let full_aligns = aligns(&tracks, &full);
    if without.len() == full.len() {
        return full_aligns.then(|| (Alignment::Full, pairs(&tracks, &full)));
    }
    match (full_aligns, aligns(&tracks, &without)) {
        (true, false) => Some((Alignment::Full, pairs(&tracks, &full))),
        (false, true) => Some((Alignment::WithoutDerived, pairs(&tracks, &without))),
        _ => None,
    }
}

/// Every scan stream (any kind) whose aligned TheDiscDB track has a description that is not blank, to
/// `lookup::description_kinds(description, track.language)` (possibly empty); with the alignment used. Empty and None
/// without a record or without a unique alignment. Spec 8.6 step 1, 8.1 last bullet, D14. Def: T8. Use: T8, T9, T10.
pub fn descriptions(title: &Title, discdb: Option<&DiscDbTitle>) -> (Option<Alignment>, BTreeMap<u32, Vec<DescriptionKind>>) {
    let Some(record) = discdb else {
        return (None, BTreeMap::new());
    };
    let Some((alignment, paired)) = align_descriptions(title, record) else {
        return (None, BTreeMap::new());
    };
    let mut described = BTreeMap::new();
    for (stream, index) in paired {
        let Some(track) = record.tracks.iter().find(|track| track.index == index) else {
            continue;
        };
        if let Some(text) = track.description.as_deref().filter(|text| !text.trim().is_empty()) {
            described.insert(stream, description_kinds(text, track.language.as_deref()));
        }
    }
    (Some(alignment), described)
}

/// Spec 8.6 step 3's criteria of one track as sort components; a smaller value sorts first.
struct Criteria {
    /// 3.1: more channels first.
    channels: i64,
    /// 3.2: the tier's rank (`tier_rank`).
    tier: i64,
    /// 3.3: an object-based extension first.
    object: i64,
    /// 3.4: the deeper, then the faster sampled track first (unknown sorts last).
    sample_size: i64,
    sample_rate: i64,
    /// 3.5: the higher bit rate first, lossy tracks only (0 for every lossless track; 1, after every rate, for a
    /// lossy track without bit rate text).
    bitrate: i64,
    /// 3.6: the earlier disc position first.
    position: i64,
}

/// The criteria of `track`.
fn criteria(track: &AudioTrack) -> Criteria {
    Criteria {
        channels: -i64::from(track.channels),
        tier: tier_rank(track.tier),
        object: if track.object.is_some() { 0 } else { 1 },
        sample_size: -i64::from(track.sample_size.unwrap_or(0)),
        sample_rate: -i64::from(track.sample_rate.unwrap_or(0)),
        bitrate: if track.codec.lossless {
            0
        } else {
            match track.bitrate_kbps {
                Some(kbps) => -i64::from(kbps),
                None => 1,
            }
        },
        position: i64::from(track.stream),
    }
}

/// Lossless 0, high-rate lossy 1, other lossy 2, low 3; an unknown tier 4, after low (spec 8.6 step 3.2).
fn tier_rank(tier: Option<Tier>) -> i64 {
    match tier {
        Some(Tier::Lossless) => 0,
        Some(Tier::HighRateLossy) => 1,
        Some(Tier::OtherLossy) => 2,
        Some(Tier::Low) => 3,
        None => 4,
    }
}

/// 8.6 step 3's sort key (ascending): (channels descending, tier, object descending, sample size descending, sample rate
/// descending, bitrate descending for lossy only, disc position) for `FirstTrack::Speakers`; for `FirstTrack::Quality`
/// tier comes before channels. An unknown tier sorts after Low; a lossy track without bitrate text sorts after every
/// lossy track with one. `first` is the answer `first_track` (D9's `prefer_most_channels` before the choices). The
/// product's copy beside audio::reference::rank (Global Constraints). Def: T8. Use: T8.
pub fn rank_key(track: &AudioTrack, first: FirstTrack) -> (i64, i64, i64, i64, i64, i64, i64) {
    let c = criteria(track);
    match first {
        FirstTrack::Speakers => (c.channels, c.tier, c.object, c.sample_size, c.sample_rate, c.bitrate, c.position),
        FirstTrack::Quality => (c.tier, c.channels, c.object, c.sample_size, c.sample_rate, c.bitrate, c.position),
    }
}

/// G1's weak track: lossy at G1_MAX_KBPS or less, or without a bit rate.
fn g1_weak(track: &AudioTrack) -> bool {
    !track.codec.lossless
        && match track.bitrate_kbps {
            Some(kbps) => kbps <= G1_MAX_KBPS,
            None => true,
        }
}

/// G1: every weak track ranked before the last lossless track moves to just after it; the order within the moved
/// tracks and within the others is kept.
fn g1(ranked: Vec<AudioTrack>) -> Vec<AudioTrack> {
    let Some(last_lossless) = ranked.iter().rposition(|track| track.codec.lossless) else {
        return ranked;
    };
    let mut front = Vec::new();
    let mut moved = Vec::new();
    let mut back = Vec::new();
    for (index, track) in ranked.into_iter().enumerate() {
        if index < last_lossless && g1_weak(&track) {
            moved.push(track);
        } else if index <= last_lossless {
            front.push(track);
        } else {
            back.push(track);
        }
    }
    front.extend(moved);
    front.extend(back);
    front
}

/// G2: a lossy top track with two channels or fewer that is not the first of its language and beats the first track
/// on channel count but on none of criteria 2 to 5 (tier, object, depth and rate, bit rate) gives way to it. Bit rate
/// counts only when the first track is lossy too: 3.5 ranks lossy tracks only, and `criteria` gives every lossless
/// track 0, which any lossy rate would beat. The top track is already known to be lossy.
fn g2(mut tracks: Vec<AudioTrack>) -> Vec<AudioTrack> {
    let applies = match tracks.first() {
        Some(top) => !top.codec.lossless && top.channels <= 2 && !top.first_of_language,
        None => false,
    };
    if !applies {
        return tracks;
    }
    let Some(first) = tracks.iter().position(|track| track.first_of_language) else {
        return tracks;
    };
    let (a, b) = (criteria(&tracks[0]), criteria(&tracks[first]));
    let later = a.tier < b.tier
        || a.object < b.object
        || a.sample_size < b.sample_size
        || a.sample_rate < b.sample_rate
        || (!tracks[first].codec.lossless && a.bitrate < b.bitrate);
    if a.channels < b.channels && !later {
        let track = tracks.remove(first);
        tracks.insert(0, track);
    }
    tracks
}

/// G1: a lossy track at G1_MAX_KBPS or less (or with no bitrate) never before a lossless track of the same language. G2: a
/// lossy top track with <= 2 channels that is not first of its language and beats the first on channel count but on no later
/// criterion gives way to the first. Returns the language's tracks reordered. `ranked` is one language's tracks in rank
/// order with `first_of_language` set; G1 applies before G2. The guards apply whatever `first_track` says (spec 8.6
/// step 4), so no answer is read. Def: T8. Use: T8.
pub fn guards(ranked: Vec<AudioTrack>) -> Vec<AudioTrack> {
    g2(g1(ranked))
}

/// The flags of a commentary: director's comments and alternate director's comments (8.6 step 1's second bullet).
const COMMENTARY_FLAGS: u32 = Flags::DIRECTORS_COMMENTS | Flags::ALT_DIRECTORS_COMMENTS;

/// What a description says a sound track is (8.6 step 1, R6, D14); None for one that marks nothing.
fn described_kind(description: DescriptionKind) -> Option<SoundKind> {
    match description {
        DescriptionKind::Commentary => Some(SoundKind::Commentary),
        DescriptionKind::AudioDescription => Some(SoundKind::AudioDescription),
        DescriptionKind::IsolatedScore => Some(SoundKind::MusicOnly),
        DescriptionKind::MusicAndEffects => Some(SoundKind::MusicAndEffects),
        DescriptionKind::Sdh | DescriptionKind::Dialogue => None,
    }
}

/// What a menu's role says a sound track is (menu maps design 5.4a, MR-1); None for the programme, which marks nothing.
fn menu_kind(role: AudioRole) -> Option<SoundKind> {
    match role {
        AudioRole::Commentary => Some(SoundKind::Commentary),
        AudioRole::AudioDescription => Some(SoundKind::AudioDescription),
        AudioRole::Programme => None,
    }
}

/// Spec 8.6 steps 1 to 6 and "Content" (RP7), in order: drop, each while its answer says so (derived 2048; flags 1, 2,
/// 4; secondary 512; duplicates by equal MD5, one copy kept: `Duplicate { of }` names the first earlier stream with
/// that MD5 that was kept, for the film's own sound only one that is the film's own sound too (KP1-E10), and for chosen
/// answers the `reference` is never one and is the one named before others (KP1-E22); described Commentary,
/// AudioDescription, IsolatedScore or MusicAndEffects through `descriptions` when the alignment is unique;
/// a language `keep::Languages` does not hold; a remembered or review Drop; the word Commentary, `settle`); keep the
/// rest and any no-language stream. What is kept although it is marked (`kinds_of`) waits for the end (`add_special`);
/// steps 2 to 6 and "Content" see the film's own sound alone: rank with `rank_key`; guards G1 and G2; order by language
/// (`Languages::place`: the answer `first_language`, then the order of the answer `sound_languages`, or the film's own
/// language and then the disc's order where every language is kept (KP1-E21); no language last), default on the very
/// first track, original flag on the original-language tracks (the English ones for an English
/// work); notes possible_commentary, lossless_original_available, no_english_audio, lossy_before_lossless (D9); reviews
/// original_language_missing, no_wanted_audio; verdicts apply only when `facts.verdict_reference` and the decision's
/// `reference` are both Some (a title without a kept track in the film's own or a chosen language has nothing to judge,
/// spec 8.6 "Content"): when they differ (spec 15: evidence measured against another reference than the rule's own
/// choice), or `facts.veto_holds` is true (D21: the rule confirms no commentary on the title), only
/// audio_reference_unclear is raised and no verdict is mapped; otherwise, for the kept streams in a language (every
/// group but NoLanguage, whose streams are not judged, spec 8.6 "Content"), ReferenceUnclear adds
/// audio_reference_unclear, Commentary and CommentaryCrossLanguage add commentary_detected (nothing dropped, D15),
/// AdPattern, NoteCommentary and NoteAd add notes; a remembered or review Keep { order, default } fixes the order and
/// the default. Confidence 0.95, or lookup::REMEMBERED_CONFIDENCE (1.00) when every audio stream of the title has a
/// remembered or review override. At planning time `facts` is empty and the ffprobe criterion is skipped (8.3). Reads
/// every answer about sound (the what-to-keep design, part 6). `work` says what the film's own language is.
///
/// Then the menu (`apply_menu`; menu maps design 5.4a; the owner's rulings of 2026-11-24; engine menu maps design parts
/// 12 and 13): a confirmation in `facts.menu` of a commentary or an audio description (MR-1; a programme role is
/// ignored and not listed) makes its stream a candidate when the stream is kept, the user gave it no word that outranks
/// the menu (MR-3, KP1-R4) and it is not the reference, nor, for chosen answers, a stream with the same packets
/// (KP1-E16), whatever its language group and whatever the content rule's verdicts, D21's veto or the measured
/// reference say (MA-1); otherwise its outcome says why not (`MenuOutcome`). The candidates are then refused together,
/// the first that holds: when a confirmation is on the reference, each is `ReferenceDisputed` (EO-11); when the first
/// arrangement has no reference and `facts.menu_play` is None, not a kept stream or itself a candidate, each is
/// `NoReference` (EO-3, Ruling FR-1). Otherwise the kept streams without the candidates are arranged again by the same
/// steps 2 to 6 and "Content": when that keeps no track and one of the film's own sound would be dropped, nothing is
/// dropped or marked and no_wanted_audio is raised (MA-2, which only chosen answers can reach); else when its reference
/// differs from the first's, nothing is dropped or marked (MR-4); else it is the decision and each candidate is dropped
/// as `AudioDrop::Menu` when its kind is left out, or else marked with that kind, and when the first arrangement raised
/// audio_reference_unclear the decision keeps it (EO-4; the commentary_detected of a stream that leaves goes with it).
/// A confirmation on the reference, and candidates without which the reference would move, add audio_reference_unclear
/// (EO-5) where the reference can change what is kept (`reference_matters`, KP1-R10), which it always can in the rules
/// from before the choices, or where a kind the menu names on the reference or a candidate is left out (KP1-E17). Notes
/// follow the arrangement's own, ascending stream: `menu_dropped` for each dropped stream (EO-2),
/// `menu_reference_conflict` for a confirmation on the reference and one, naming no stream, for a reference that would
/// move (EO-5); the other outcomes raise none. Step 1, D13's duplicates and the confidence are untouched (MR-14), and
/// the verdicts apply to the tracks that remain as they do to any title. Without confirmations the decision is the one
/// without the menu, `menu` empty.
///
/// For chosen answers three things differ from the rules from before the choices (KP1-R3). The reference comes from the
/// title (`reference`), not from the arrangement, and step 1 knows it already (KP1-E22). After the menu, one track of
/// each language is picked (`first_tracks`): `sound_tracks: first` leaves out the others (`not_first`), and the tracks
/// that stay are arranged once more with the picked ones in front of their languages (KP1-E11) and no suspected or only
/// added one in front of the file while there is another (KP1-E20). What is noted and asked follows the answers (the
/// what-to-keep design, part 9.3): `reference_in_doubt` before the menu, `noted_and_asked` on the last arrangement,
/// which also gives `in_doubt`.
///
/// Last come the kept tracks that are not the film's own sound (the what-to-keep design, part 9.4): `add_special`
/// names them and places them after the others, and a simpler copy whose track did not stay is `Derived` (KP1-R5).
/// Def: T8. Use: T13, T16.
pub fn decide_audio(title: &Title, work: &Wanted, facts: &AudioFacts<'_>, answers: &Answers) -> AudioDecision {
    let audio = title.streams_of(StreamKind::Audio);
    let languages = TitleLanguages::of(&audio, work, answers);
    let (description_alignment, described) = descriptions(title, facts.discdb);
    let overrides = overrides_of(title, facts);
    // For chosen answers the track that others are measured against is known before step 1 (KP1-E22).
    let main = if answers.before_choices { None } else { reference(title, work, facts, answers) };
    let mut sound = step_one(title, facts, answers, &languages, &described, &overrides, main);
    // One arrangement with its reference: for chosen answers the title's, `without` the streams the menu names.
    let arranged_without = |streams: &[&Stream], without: &[u32]| {
        let mut arranged = arrange(streams, work, facts, answers, &languages, &overrides, None);
        if !answers.before_choices {
            arranged.reference = reference_without(title, work, facts, answers, without);
        }
        arranged
    };
    let mut arranged = arranged_without(&sound.kept_streams, &[]);
    // Judged on all of these tracks: neither the menu's word (EO-4) nor the pick of the first ones takes it back.
    let doubted = if answers.before_choices {
        let (_, reviews) = noted_before_choices(&arranged, work, facts, &languages);
        reviews.contains(&ReviewReason::AudioReferenceUnclear)
    } else {
        reference_in_doubt(title, &arranged, facts, answers, &languages)
    };
    let matters =
        arranged.reference.is_some_and(|reference| reference_matters(title, reference, answers, &languages));
    let MenuSays { mut menu, notes: said, reviews: asked } =
        apply_menu(facts, answers, &overrides, matters, &mut sound, &mut arranged, arranged_without);
    let StepOne { mut dropped, mut kept_streams, special, added, foreign } = sound;
    let (mut notes, mut reviews, in_doubt) = if answers.before_choices {
        let (notes, reviews) = noted_before_choices(&arranged, work, facts, &languages);
        (notes, reviews, Vec::new())
    } else {
        // One track in front of each language, picked among what the menu left (KP1-E11), or that one alone; and a
        // clear one in front of them all (KP1-E20).
        let against = Against { verdicts: counted_verdicts(facts, &arranged), added };
        let picked = first_tracks(&arranged, &against, &languages);
        if answers.sound_tracks == SoundTracks::First {
            let others = not_first(&arranged.kept, &picked, &against, answers, &languages, &overrides);
            kept_streams.retain(|stream| !others.contains(&stream.number));
            dropped.extend(others.into_iter().map(|stream| (stream, AudioDrop::NotFirst)));
        }
        let front = Some((&picked, &against));
        arranged.kept = arrange(&kept_streams, work, facts, answers, &languages, &overrides, front).kept;
        noted_and_asked(&arranged.kept, &against, work, answers, &languages, &overrides, foreign)
    };
    if doubted {
        reviews.push(ReviewReason::AudioReferenceUnclear);
    }
    let left_behind = add_special(title, &special, work, facts, &languages, &mut arranged.kept);
    // A copy that the menu named goes with its track all the same (KP1-R5).
    for applied in menu.iter_mut().filter(|applied| applied.outcome == MenuOutcome::Marked) {
        if left_behind.contains(&applied.stream) {
            applied.outcome = MenuOutcome::NotKept;
        }
    }
    dropped.extend(left_behind.into_iter().map(|stream| (stream, AudioDrop::Derived)));
    dropped.sort_by_key(|(stream, _)| audio.iter().position(|candidate| candidate.number == *stream));
    notes.extend(said);
    let is_doubt = |reviews: &[ReviewReason]| reviews.contains(&ReviewReason::AudioReferenceUnclear);
    let doubted_by_menu = !answers.before_choices && is_doubt(&asked) && !is_doubt(&reviews);
    reviews.extend(asked);
    AudioDecision {
        kept: arranged.kept,
        dropped,
        reference: arranged.reference,
        verdict_reference: facts.verdict_reference,
        notes,
        reviews: sorted_unique(reviews),
        confidence: confidence_of(&audio, &overrides),
        description_alignment,
        menu,
        in_doubt,
        remembered_by: marks_of(title, facts, answers, &overrides),
        doubted_by_menu,
    }
}

/// What step 1 makes of a title's audio streams (`step_one`), and then the menu (`apply_menu`).
struct StepOne<'a> {
    /// The streams left out, with the reason: step 1's in scan order, then the menu's.
    dropped: Vec<(u32, AudioDrop)>,
    /// The kept streams that are the film's own sound.
    kept_streams: Vec<&'a Stream>,
    /// The kept streams that are something else, with what they are, in scan order.
    special: Vec<(&'a Stream, Vec<SoundKind>)>,
    /// The streams that only the user's "keep" makes the film's own sound.
    added: BTreeSet<u32>,
    /// Whether a track of the film's own sound was left out that is in a language that is not kept, whatever the
    /// reason names.
    foreign: bool,
}

/// Spec 8.6 step 1 over the title's audio streams, with the user's words (`rule_drop`, `settle`) and what each kept
/// stream is (`kinds_of`). `main` is the track that others are measured against (`reference`), None in the rules from
/// before the choices: it is never left out as the second copy of an earlier track, so that `sound_tracks: first`
/// cannot take both of them, and a later track with its packets is a copy of it (KP1-E22).
fn step_one<'a>(
    title: &'a Title,
    facts: &AudioFacts<'_>,
    answers: &Answers,
    languages: &TitleLanguages<'_>,
    described: &BTreeMap<u32, Vec<DescriptionKind>>,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
    main: Option<u32>,
) -> StepOne<'a> {
    let mut dropped = Vec::new();
    let mut kept_streams: Vec<&Stream> = Vec::new();
    let mut special: Vec<(&Stream, Vec<SoundKind>)> = Vec::new();
    // The MD5 of every earlier stream that was kept, so a duplicate names a kept copy and one copy always survives
    // (D13), with whether that stream is the film's own sound.
    let mut packets: Vec<(u32, String, bool)> = Vec::new();
    let mut added: BTreeSet<u32> = BTreeSet::new();
    let mut foreign = false;
    for stream in title.streams_of(StreamKind::Audio) {
        let action = overrides.get(&stream.number);
        let kinds = kinds_of(stream, described, action);
        let md5 = facts.md5.get(&stream.number);
        // The film's own sound is no second copy of a kept commentary or the like (KP1-E10). Of the earlier streams
        // the first one counts, but `main` before the others.
        let twin = md5.filter(|_| main != Some(stream.number)).and_then(|md5| {
            let same = packets.iter().filter(|(_, seen, own)| seen == md5 && (*own || !kinds.is_empty()));
            same.map(|(of, ..)| *of).min_by_key(|of| Some(*of) != main)
        });
        let rule = rule_drop(title, stream, twin, action, languages, described, answers);
        if user_kept(overrides, stream.number) && (rule.is_some() || is_marked(stream, described)) {
            added.insert(stream.number);
        }
        if let Some(why) = settle(rule, action, answers) {
            foreign |= kinds.is_empty() && in_a_language_left_out(stream, languages);
            dropped.push((stream.number, why));
            continue;
        }
        // A simpler copy makes no later track the same track twice (KP1-R5).
        if let Some(md5) = md5.filter(|_| !kinds.contains(&SoundKind::SimplerCopy)) {
            packets.push((stream.number, md5.clone(), kinds.is_empty()));
        }
        if kinds.is_empty() {
            kept_streams.push(stream);
        } else {
            special.push((stream, kinds));
        }
    }
    StepOne { dropped, kept_streams, special, added, foreign }
}

/// The sound languages kept for one title, with the language codes of all its audio streams in scan order, which
/// orders the languages behind the leading ones when every language is kept (`Languages::place`); a stream that is
/// dropped does not change it.
struct TitleLanguages<'a> {
    kept: Languages,
    disc: Vec<&'a str>,
}

impl<'a> TitleLanguages<'a> {
    /// The languages `answers` keep of a title with these audio streams.
    fn of(audio: &[&'a Stream], work: &Wanted, answers: &Answers) -> TitleLanguages<'a> {
        TitleLanguages {
            kept: Languages::of_sound(answers, work),
            disc: audio.iter().filter_map(|stream| stream.language.as_deref()).collect(),
        }
    }

    /// The place of a track's language, 0 for the first (`Languages::place`); None for a track without a language or in
    /// one that is not kept.
    fn place(&self, track: &AudioTrack) -> Option<usize> {
        self.kept.place(track.language.as_deref()?, &self.disc)
    }

    /// The sort key that orders tracks by their languages, those without a kept one last: the flag stands before the
    /// place, since None would sort before every place.
    fn order(&self, track: &AudioTrack) -> (bool, Option<usize>) {
        let place = self.place(track);
        (place.is_none(), place)
    }
}

/// One arrangement of the film's own sound among the streams step 1 kept: the kept tracks in final order with their
/// flags, the rule's order and the reference.
struct Arrangement {
    /// In final order, flags and names set.
    kept: Vec<AudioTrack>,
    /// The streams in the rule's order, before the picked ones are put in front (`first_tracks`) and before the user's
    /// own places (`keep_orders`).
    ranked: Vec<u32>,
    /// The programme reference: of the rule's order (`reference_of`), in whose place `decide_audio` puts the title's
    /// own for chosen answers (`reference_without`).
    reference: Option<u32>,
}

/// Steps 2 to 5 over `streams`: rank, guards, order, reference, flags, the overrides' order and default. `front` moves
/// tracks forward before the user's own places are given, and the others keep the rule's order: the picked ones
/// (`first_tracks`) stand in front of their languages (KP1-E11); then, when the very first track is held back
/// (`Against::holds_back`), the first one that is not goes before them all (KP1-E20), and without such a track nothing
/// moves. `decide_audio` calls it for step 1's kept streams that are the film's own sound, again without the menu's
/// candidates (design 5.4a) and, for chosen answers, a last time with `front` over the ones that stay, so all of them
/// come from the same steps.
fn arrange(
    streams: &[&Stream],
    work: &Wanted,
    facts: &AudioFacts<'_>,
    answers: &Answers,
    languages: &TitleLanguages<'_>,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
    front: Option<(&BTreeSet<u32>, &Against)>,
) -> Arrangement {
    let tracks: Vec<AudioTrack> = streams.iter().map(|stream| track_of(stream, work, facts, languages)).collect();
    let mut ordered = rank_and_order(tracks, languages, answers.first_track);
    let ranked = ordered.iter().map(|track| track.stream).collect();
    let reference = reference_of(&ordered, work, languages);
    if let Some((picked, against)) = front {
        // A stable sort by the order of the languages, which the tracks stand in already, moves the picked ones alone.
        ordered.sort_by_key(|track| (languages.order(track), !picked.contains(&track.stream)));
        if let Some(clear) = ordered.iter().position(|track| !against.holds_back(track.stream)) {
            ordered[..=clear].rotate_right(1);
        }
    }
    let mut kept = finish(keep_orders(ordered, overrides), work);
    override_defaults(&mut kept, overrides, answers);
    Arrangement { kept, ranked, reference }
}

/// The notes and reviews (not yet sorted) of the rules from before the choices (KP1-R3): step 6's and D9's notes and
/// step 6's gaps, then what the verdicts add.
fn noted_before_choices(
    arranged: &Arrangement,
    work: &Wanted,
    facts: &AudioFacts<'_>,
    languages: &TitleLanguages<'_>,
) -> (Vec<Noted>, Vec<ReviewReason>) {
    let mut notes = notes_of(&arranged.kept, languages, &BTreeSet::new(), None);
    let mut reviews = gaps(&arranged.kept, work);
    apply_verdicts(facts, arranged.reference, &arranged.kept, &mut notes, &mut reviews);
    (notes, reviews)
}

/// How much a verdict says against a track as the film's own sound (the what-to-keep design, part 5.1). In the derived
/// order the pick of the first track prefers the smaller one, and no doubt at all to both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Doubt {
    /// The content rule notes that it may be something else.
    Noted,
    /// The content rule finds the commentary pattern.
    Suspected,
}

/// The doubt a verdict casts on its track, with what the track would then be; None for a verdict that casts none.
fn doubt_of(verdict: Verdict) -> Option<(Doubt, SoundKind)> {
    match verdict {
        Verdict::Commentary | Verdict::CommentaryCrossLanguage => Some((Doubt::Suspected, SoundKind::Commentary)),
        Verdict::NoteCommentary => Some((Doubt::Noted, SoundKind::Commentary)),
        Verdict::AdPattern | Verdict::NoteAd => Some((Doubt::Noted, SoundKind::AudioDescription)),
        Verdict::Duplicate | Verdict::ReferenceUnclear | Verdict::Keep | Verdict::NotJudged => None,
    }
}

/// The verdicts that say something of their tracks for chosen answers: those on the arrangement's tracks in a language
/// (every group but NoLanguage, whose streams are not judged, spec 8.6 "Content") when they were measured against its
/// reference and no veto holds (D21), else none.
fn counted_verdicts(facts: &AudioFacts<'_>, arranged: &Arrangement) -> BTreeMap<u32, Verdict> {
    if arranged.reference.is_none() || facts.verdict_reference != arranged.reference || facts.veto_holds {
        return BTreeMap::new();
    }
    let judged = arranged.kept.iter().filter(|track| track.group != LangGroup::NoLanguage);
    judged.filter_map(|track| Some((track.stream, *facts.verdicts.get(&track.stream)?))).collect()
}

/// What speaks against tracks as the ones to stand first, for chosen answers (KP1-E11, KP1-E20).
struct Against {
    /// The verdicts that count (`counted_verdicts`), on a track the user kept too.
    verdicts: BTreeMap<u32, Verdict>,
    /// The streams that only the user's "keep" makes the film's own sound (`StepOne.added`).
    added: BTreeSet<u32>,
}

impl Against {
    /// The doubt the verdict casts on this stream, with what it would then be.
    fn doubt(&self, stream: u32) -> Option<(Doubt, SoundKind)> {
        self.verdicts.get(&stream).and_then(|verdict| doubt_of(*verdict))
    }

    /// Whether the stream is an added one or a verdict casts a doubt on it.
    fn any(&self, stream: u32) -> bool {
        self.added.contains(&stream) || self.doubt(stream).is_some()
    }

    /// Whether the stream does not play first in the file while another can (KP1-E20): it is an added one, or a verdict
    /// suspects it. One that is only noted may, since a note is no reason to go against the first language the user
    /// chose.
    fn holds_back(&self, stream: u32) -> bool {
        self.added.contains(&stream) || matches!(self.doubt(stream), Some((Doubt::Suspected, _)))
    }
}

/// Whether the measures leave it open which track is the film's sound, for chosen answers (the what-to-keep design,
/// part 9.3), judged on the arrangement before the menu and before the first tracks are picked. The causes are those of
/// `apply_verdicts`: a verdict of reference-unclear, D21's veto, or a measure against another track. A verdict counts
/// only on a track of the film's own sound in a language, and the other two causes only beside such a verdict.
fn reference_in_doubt(
    title: &Title,
    arranged: &Arrangement,
    facts: &AudioFacts<'_>,
    answers: &Answers,
    languages: &TitleLanguages<'_>,
) -> bool {
    let (Some(measured), Some(reference)) = (facts.verdict_reference, arranged.reference) else {
        return false;
    };
    let in_a_language = arranged.kept.iter().filter(|track| track.group != LangGroup::NoLanguage);
    let verdicts: Vec<Verdict> =
        in_a_language.filter_map(|track| facts.verdicts.get(&track.stream).copied()).collect();
    let unclear = measured != reference || facts.veto_holds || verdicts.contains(&Verdict::ReferenceUnclear);
    !verdicts.is_empty() && unclear && reference_matters(title, reference, answers, languages)
}

/// Whether a doubt about the reference can change what is kept (the what-to-keep design, part 9.3): commentaries are
/// left out, one track for each language is kept, or the reference is in a language that is not kept, so that a lone
/// commentary could pass for the film's sound (KP1-R10). In the rules from before the choices it always holds, since
/// they leave commentaries out.
fn reference_matters(title: &Title, reference: u32, answers: &Answers, languages: &TitleLanguages<'_>) -> bool {
    let stream = title.streams.iter().find(|stream| stream.number == reference);
    let language = stream.and_then(|stream| stream.language.as_deref());
    answers.commentaries == KeepOrLeave::LeaveOut
        || answers.sound_tracks == SoundTracks::First
        || !language.is_some_and(|code| languages.kept.contains(code))
}

/// The track of each chosen language that stands in front of the others, whatever the answer `sound_tracks` says
/// (KP1-E11), and that `first` keeps (the what-to-keep design, part 5.1): the first in the rule's order that no verdict
/// speaks against, else the first noted one, else the first one. The user's "keep" adds a track and takes no other
/// one's place: a track that is the film's own sound only by that word is not picked, a verdict speaks against a kept
/// track all the same here, and the places the user gave do not count.
fn first_tracks(arranged: &Arrangement, against: &Against, languages: &TitleLanguages<'_>) -> BTreeSet<u32> {
    let degree = |stream: u32| against.doubt(stream).map(|(degree, _)| degree);
    let mut picked: BTreeMap<usize, u32> = BTreeMap::new();
    for &stream in arranged.ranked.iter().filter(|stream| !against.added.contains(*stream)) {
        let track = arranged.kept.iter().find(|track| track.stream == stream);
        let Some(place) = track.and_then(|track| languages.place(track)) else {
            continue;
        };
        let first = picked.entry(place).or_insert(stream);
        if degree(stream) < degree(*first) {
            *first = stream;
        }
    }
    picked.into_values().collect()
}

/// The streams that `sound_tracks: first` leaves out (the what-to-keep design, part 5.1): in each chosen language all
/// but the `picked` one. A suspected or noted track stays when the answer keeps what it would be, and one the user kept
/// always does.
fn not_first(
    kept: &[AudioTrack],
    picked: &BTreeSet<u32>,
    against: &Against,
    answers: &Answers,
    languages: &TitleLanguages<'_>,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
) -> Vec<u32> {
    let stays = |stream: u32| {
        picked.contains(&stream)
            || user_kept(overrides, stream)
            || against.doubt(stream).is_some_and(|(_, kind)| answers.keeps(kind.key()) == Some(true))
    };
    let others = kept.iter().filter(|track| languages.place(track).is_some() && !stays(track.stream));
    others.map(|track| track.stream).collect()
}

/// What is noted and asked for chosen answers (the what-to-keep design, part 9.3) over `kept`, the film's own sound in
/// final order, but for the doubt about the reference (`reference_in_doubt`): step 6's and D9's notes, then by stream
/// what the counted verdicts say. A track the user kept is neither suspected nor noted. A suspected one raises
/// commentary_detected while commentaries are left out, and else a note in place of step 6's guess on it. The third
/// value is the tracks that commentary_detected is raised about, ascending (KP3-R13). `foreign` is `StepOne.foreign`.
fn noted_and_asked(
    kept: &[AudioTrack],
    against: &Against,
    work: &Wanted,
    answers: &Answers,
    languages: &TitleLanguages<'_>,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
    foreign: bool,
) -> (Vec<Noted>, Vec<ReviewReason>, Vec<u32>) {
    let judged: BTreeMap<u32, Verdict> = kept
        .iter()
        .filter(|track| !user_kept(overrides, track.stream))
        .filter_map(|track| Some((track.stream, *against.verdicts.get(&track.stream)?)))
        .collect();
    let is_suspected = |verdict: Verdict| matches!(doubt_of(verdict), Some((Doubt::Suspected, _)));
    let suspected: BTreeSet<u32> =
        judged.iter().filter(|(_, verdict)| is_suspected(**verdict)).map(|(stream, _)| *stream).collect();
    let mut notes = notes_of(kept, languages, &suspected, Some(against));
    let programme: Vec<&AudioTrack> = kept.iter().filter(|track| !suspected.contains(&track.stream)).collect();
    let mut reviews = chosen_gaps(&programme, work, languages, overrides, foreign);
    let mut in_doubt = Vec::new();
    for (&stream, &verdict) in &judged {
        if suspected.contains(&stream) {
            if answers.commentaries == KeepOrLeave::LeaveOut {
                reviews.push(ReviewReason::CommentaryDetected);
                in_doubt.push(stream);
                continue;
            }
            notes.retain(|noted| (noted.note, noted.stream) != (Note::PossibleCommentary, Some(stream)));
        }
        if let Some((note, detail)) = verdict_note(stream, verdict) {
            push_note(&mut notes, note, stream, detail);
        }
    }
    (notes, reviews, in_doubt)
}

/// Step 6's gaps for chosen answers (the what-to-keep design, part 9.3), judged on `programme`, the kept tracks of the
/// film's own sound that nothing suspects. original_language_missing: the film's own language is known and chosen, and
/// none of them is in it; for an English film a track without a language is enough, and nothing is missed when none is
/// kept at all (KP1-R8). no_wanted_audio: none is kept, where one without a language does not count when a track in a
/// language that is not kept was left out (`foreign`), unless the user kept it.
fn chosen_gaps(
    programme: &[&AudioTrack],
    work: &Wanted,
    languages: &TitleLanguages<'_>,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
    foreign: bool,
) -> Vec<ReviewReason> {
    let nameless = |track: &AudioTrack| is_no_language(track.language.as_deref());
    let mut reviews = Vec::new();
    let own_chosen = own_language(work).is_some_and(|codes| codes.iter().any(|code| languages.kept.contains(code)));
    let own_kept = programme.iter().any(|track| in_own_language(track, work));
    // Of the films whose own language is known, this is true of the English ones alone.
    let excused = work.original_is_english && (programme.is_empty() || programme.iter().any(|track| nameless(track)));
    if own_chosen && !own_kept && !excused {
        reviews.push(ReviewReason::OriginalLanguageMissing);
    }
    if !programme.iter().any(|track| !foreign || !nameless(track) || user_kept(overrides, track.stream)) {
        reviews.push(ReviewReason::NoWantedAudio);
    }
    reviews
}

/// What the menu says of a title's sound (`apply_menu`), beside the tracks it drops and marks.
struct MenuSays {
    /// Every confirmation of a commentary or an audio description with its outcome, ascending stream.
    menu: Vec<MenuApplied>,
    /// `menu_notes`, then the one naming no stream for a reference that would move (EO-5).
    notes: Vec<Noted>,
    /// The reasons it adds, not yet sorted.
    reviews: Vec<ReviewReason>,
}

/// The menu's half of the decision (`decide_audio`; menu maps design 5.4a, EO-3, EO-5, EO-11, MA-2, MR-4) over the kept
/// streams in `sound` and their arrangement. The candidates (`menu_outcomes`) are refused together, or they all leave
/// the film's own sound, dropped or marked (`drop_or_mark`), and `arranged` becomes the arrangement without them.
/// `arranged_without` makes that one from the streams that remain and the candidates; `matters` is `reference_matters`.
fn apply_menu(
    facts: &AudioFacts<'_>,
    answers: &Answers,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
    matters: bool,
    sound: &mut StepOne<'_>,
    arranged: &mut Arrangement,
    arranged_without: impl Fn(&[&Stream], &[u32]) -> Arrangement,
) -> MenuSays {
    let mut menu = menu_outcomes(facts, arranged, &sound.special, answers, overrides);
    let is_candidate = |applied: &MenuApplied| matches!(applied.outcome, MenuOutcome::Dropped | MenuOutcome::Marked);
    // A doubt about the reference is asked about also where the menu names a kind on it, or on a candidate, that is
    // left out: the drop that is refused is then what the user asked for (KP1-E17).
    let left_out = |role: AudioRole| menu_kind(role).is_some_and(|kind| answers.keeps(kind.key()) == Some(false));
    let asks = matters
        || menu.iter().any(|applied| {
            (applied.outcome == MenuOutcome::Reference || is_candidate(applied)) && left_out(applied.role)
        });
    let candidates: Vec<u32> =
        menu.iter().filter(|applied| is_candidate(applied)).map(|applied| applied.stream).collect();
    let mut moved: Option<Noted> = None;
    let mut reviews: Vec<ReviewReason> = Vec::new();
    // The menu disputes the reference (EO-5, EO-11).
    let disputed = menu.iter().any(|applied| applied.outcome == MenuOutcome::Reference);
    if disputed && asks {
        reviews.push(ReviewReason::AudioReferenceUnclear);
    }
    if !candidates.is_empty() {
        let own = |stream: u32| arranged.kept.iter().any(|track| track.stream == stream);
        // Play's stream counts only when it is kept and is not itself a candidate (EO-3, Ruling FR-1).
        let play_kept = facts.menu_play.is_some_and(|play| !candidates.contains(&play) && own(play));
        // EO-11 first, then EO-3; the second arrangement is made only when neither refuses.
        let refused = if disputed {
            Some(MenuOutcome::ReferenceDisputed)
        } else if arranged.reference.is_none() && !play_kept {
            Some(MenuOutcome::NoReference)
        } else {
            let remaining: Vec<&Stream> =
                sound.kept_streams.iter().copied().filter(|stream| !candidates.contains(&stream.number)).collect();
            let second = arranged_without(&remaining, &candidates);
            // Only a drop of the film's own sound can leave none of it: a marked track stays, a special one is no part.
            let drops_own = menu.iter().any(|applied| applied.outcome == MenuOutcome::Dropped && own(applied.stream));
            // MA-2 before MR-4: a title without a reference has None in both arrangements, so only this protects it.
            // In the rules from before the choices it can no longer be reached (Ruling FR-1): a title with a reference
            // keeps it, which is never a candidate, and one without keeps Play's stream, which EO-3 has made sure is
            // kept and not a candidate. For chosen answers it can: their reference may be in a language left out.
            if drops_own && second.kept.is_empty() {
                reviews.push(ReviewReason::NoWantedAudio);
                Some(MenuOutcome::WouldLeaveNone)
            } else if second.reference != arranged.reference {
                if asks {
                    reviews.push(ReviewReason::AudioReferenceUnclear);
                }
                moved = Some(reference_moved_note(&candidates, arranged.reference, second.reference, answers));
                Some(MenuOutcome::ReferenceWouldChange)
            } else {
                *arranged = second;
                drop_or_mark(sound, &menu);
                None
            }
        };
        if let Some(outcome) = refused {
            for applied in menu.iter_mut().filter(|applied| is_candidate(applied)) {
                applied.outcome = outcome;
            }
        }
    }
    let mut notes = menu_notes(facts, &menu, arranged.reference);
    notes.extend(moved);
    MenuSays { menu, notes, reviews }
}

/// Takes the menu's candidates, which no guard refused, out of the film's own sound: the `Dropped` ones are left out as
/// `AudioDrop::Menu`, and each `Marked` one is a special track (`add_special`) of the kind the menu names, beside the
/// kinds it has already, in the order of `SoundKind::ALL` (KP1-R7).
fn drop_or_mark(sound: &mut StepOne<'_>, menu: &[MenuApplied]) {
    for applied in menu {
        let number = applied.stream;
        match applied.outcome {
            MenuOutcome::Dropped => {
                sound.kept_streams.retain(|stream| stream.number != number);
                sound.special.retain(|(stream, _)| stream.number != number);
                sound.dropped.push((number, AudioDrop::Menu { role: applied.role }));
            }
            MenuOutcome::Marked => {
                if let Some(position) = sound.kept_streams.iter().position(|stream| stream.number == number) {
                    let stream = sound.kept_streams.remove(position);
                    sound.special.push((stream, Vec::new()));
                }
                let named = menu_kind(applied.role);
                for (_, kinds) in sound.special.iter_mut().filter(|(stream, _)| stream.number == number) {
                    let all = SoundKind::ALL.into_iter();
                    *kinds = all.filter(|kind| kinds.contains(kind) || named == Some(*kind)).collect();
                }
            }
            _ => {}
        }
    }
    sound.special.sort_by_key(|(stream, _)| stream.number);
}

/// Every confirmation of a commentary or an audio description in `facts.menu`, ascending stream, with its outcome on
/// the `first` arrangement and the `special` tracks beside it (design 5.4a, MR-1, MR-3, MA-1): `Dropped` or `Marked` is
/// a candidate, which `apply_menu` keeps or turns into `ReferenceDisputed` (EO-11), `NoReference` (EO-3),
/// `WouldLeaveNone` (MA-2, which only chosen answers can reach) or `ReferenceWouldChange` (MR-4). For chosen answers a
/// stream with the reference's packets (equal `facts.md5`) counts as the reference, whatever became of either: what the
/// menu says of the one it says of the other (KP1-E16). But not a stream that the user gave a word: that settles what
/// the menu says of it (KP1-E18). A reference without a checksum has no such stream. A programme confirmation is not
/// listed.
fn menu_outcomes(
    facts: &AudioFacts<'_>,
    first: &Arrangement,
    special: &[(&Stream, Vec<SoundKind>)],
    answers: &Answers,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
) -> Vec<MenuApplied> {
    let packets = first.reference.and_then(|reference| facts.md5.get(&reference)).filter(|_| !answers.before_choices);
    let mut menu = Vec::new();
    for (&stream, confirmation) in &facts.menu {
        let Some(kind) = menu_kind(confirmation.role) else {
            continue;
        };
        let kept = first.kept.iter().any(|track| track.stream == stream)
            || special.iter().any(|(other, _)| other.number == stream);
        let is_twin = !overrides.contains_key(&stream)
            && packets.is_some_and(|packets| facts.md5.get(&stream) == Some(packets));
        let is_reference = first.reference == Some(stream) || is_twin;
        menu.push(MenuApplied {
            stream,
            role: confirmation.role,
            choices: confirmation.choices.clone(),
            outcome: menu_outcome(stream, kind, kept, is_reference, answers, overrides),
        });
    }
    menu
}

/// The notes of the listed confirmations, ascending stream (engine menu maps design part 12): `menu_dropped` for each
/// `Dropped` stream (EO-2) and `menu_reference_conflict` for each `Reference` stream (EO-5), which is the `reference`
/// or has its packets (KP1-E16); the other outcomes raise none (EM-9).
fn menu_notes(facts: &AudioFacts<'_>, menu: &[MenuApplied], reference: Option<u32>) -> Vec<Noted> {
    let mut notes = Vec::new();
    for applied in menu {
        let labels = facts.menu.get(&applied.stream).map(|confirmation| labels_text(&confirmation.labels));
        let labels = labels.unwrap_or_default();
        let role = role_phrase(applied.role);
        let (note, detail) = match applied.outcome {
            MenuOutcome::Dropped => (
                Note::MenuDropped,
                format!("the disc's menu calls stream {} {role}{labels}; dropped on the menu's word", applied.stream),
            ),
            MenuOutcome::Reference => {
                let place = match reference.filter(|reference| *reference != applied.stream) {
                    Some(reference) => format!("the same track as the programme reference, stream {reference}"),
                    None => "the programme reference".to_string(),
                };
                (
                    Note::MenuReferenceConflict,
                    format!(
                        "the disc's menu calls stream {}, {place}, {role}{labels}; nothing was dropped on the menu's \
                         word",
                        applied.stream
                    ),
                )
            }
            _ => continue,
        };
        notes.push(Noted { note, stream: Some(applied.stream), detail });
    }
    notes
}

/// The note `menu_reference_conflict` naming no stream for `candidates` without which the reference would move from
/// `first` to `second` (EO-5): "(stream 3)" for one candidate, "(streams 3, 4)" for more, "none" for a reference that
/// would be lost. For chosen answers it has its own words, since the tracks may be ones that would only be marked.
fn reference_moved_note(candidates: &[u32], first: Option<u32>, second: Option<u32>, answers: &Answers) -> Noted {
    let listed: Vec<String> = candidates.iter().map(u32::to_string).collect();
    let streams = if listed.len() == 1 { format!("stream {}", listed[0]) } else { format!("streams {}", listed.join(", ")) };
    let reference = |stream: Option<u32>| stream.map_or_else(|| "none".to_string(), |stream| stream.to_string());
    let (first, second) = (reference(first), reference(second));
    let detail = if answers.before_choices {
        format!(
            "dropping the tracks the menu confirms ({streams}) would change the programme reference from {first} to \
             {second}; none dropped"
        )
    } else {
        format!(
            "without the tracks the menu names ({streams}) the audio reference would move from {first} to {second}; \
             the tracks stay as they are"
        )
    };
    Noted { note: Note::MenuReferenceConflict, stream: None, detail }
}

/// The role as a note's sentence names it: "a commentary" or "an audio description" (a programme role is never
/// listed, so never noted).
fn role_phrase(role: AudioRole) -> &'static str {
    match role {
        AudioRole::Commentary => "a commentary",
        AudioRole::AudioDescription => "an audio description",
        AudioRole::Programme => "the programme",
    }
}

/// The shown labels as a note writes them, " (" and ")" around them: each in double quotes, joined with ", ", a label
/// that `menu::line_text` would escape written as it writes it, so the detail stays one line (EP-6); empty when there
/// are no labels.
fn labels_text(labels: &[String]) -> String {
    if labels.is_empty() {
        return String::new();
    }
    let quoted: Vec<String> = labels
        .iter()
        .map(|label| {
            let line = crate::menu::line_text(label);
            if line == *label {
                format!("\"{label}\"")
            } else {
                line
            }
        })
        .collect();
    format!(" ({})", quoted.join(", "))
}

/// The outcome of one confirmation that `stream` is of this `kind`: the first of `Reference`, `NotKept` and
/// `Overridden` that holds, else a candidate's, `Marked` when the answer keeps the kind and `Dropped` when it does not.
/// The reference comes first because for chosen answers it can be a track that is left out; one the user said "keep" to
/// is `Overridden`. `is_reference` holds for a track with the reference's packets only without any word of the user
/// (KP1-E18), so such a word ends in `Overridden` on a kept track and in `NotKept` on one that is left out. The content
/// rule's verdicts are not read (MA-1).
fn menu_outcome(
    stream: u32,
    kind: SoundKind,
    kept: bool,
    is_reference: bool,
    answers: &Answers,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
) -> MenuOutcome {
    if is_reference && !user_kept(overrides, stream) {
        return MenuOutcome::Reference;
    }
    if !kept {
        return MenuOutcome::NotKept;
    }
    if matches!(overrides.get(&stream), Some((AudioOverride::Keep { .. } | AudioOverride::Commentary, _))) {
        return MenuOutcome::Overridden;
    }
    if answers.keeps(kind.key()) == Some(true) {
        MenuOutcome::Marked
    } else {
        MenuOutcome::Dropped
    }
}

/// Step 1's reason to drop `stream`, or None: the bullets in the spec's order, the first that holds naming the reason,
/// each only while its answer leaves such a track out (the what-to-keep design, part 5.1). `twin` is the earlier kept
/// stream with the same MD5, a simpler copy aside, as `step_one` finds it. The user's word "commentary" outranks the
/// marks of the disc and of TheDiscDB (KP1-R4), but not in the rules from before the choices (KP1-R3).
fn rule_drop(
    title: &Title,
    stream: &Stream,
    twin: Option<u32>,
    action: Option<&(AudioOverride, Source)>,
    languages: &TitleLanguages<'_>,
    described: &BTreeMap<u32, Vec<DescriptionKind>>,
    answers: &Answers,
) -> Option<AudioDrop> {
    let left_out = |key: Key| answers.keeps(key) == Some(false);
    let marks_count = answers.before_choices || !matches!(action, Some((AudioOverride::Commentary, _)));
    let copy = marks_count && stream.flags.has(Flags::DERIVED);
    if copy && (left_out(Key::SimplerCopy) || copied_from(title, stream).is_none()) {
        return Some(AudioDrop::Derived);
    }
    if marks_count {
        let commentary = if left_out(Key::Commentaries) { COMMENTARY_FLAGS } else { 0 };
        let blind = if left_out(Key::SoundForBlind) { Flags::VISUALLY_IMPAIRED } else { 0 };
        let flags = stream.flags.0 & (commentary | blind);
        if flags != 0 {
            return Some(AudioDrop::Flagged { flags });
        }
        if stream.flags.has(Flags::SECONDARY_AUDIO) && left_out(Key::PictureInPicture) {
            return Some(AudioDrop::Secondary);
        }
    }
    if let Some(of) = twin.filter(|_| !copy && left_out(Key::SameTrackTwice)) {
        return Some(AudioDrop::Duplicate { of });
    }
    if marks_count {
        let kind = described.get(&stream.number).and_then(|kinds| {
            kinds.iter().copied().find(|kind| described_kind(*kind).is_some_and(|kind| left_out(kind.key())))
        });
        if let Some(kind) = kind {
            return Some(AudioDrop::Described { kind });
        }
    }
    in_a_language_left_out(stream, languages).then_some(AudioDrop::UnwantedLanguage)
}

/// Whether the stream is in a language that is not kept; one without a language is in none.
fn in_a_language_left_out(stream: &Stream, languages: &TitleLanguages<'_>) -> bool {
    stream.language.as_deref().is_some_and(|code| !is_no_language(Some(code)) && !languages.kept.contains(code))
}

/// What a stream is besides the film's own sound (the what-to-keep design, part 5.1), in the order of `SoundKind::ALL`,
/// so the first one names it (KP1-R7); empty for the film's own sound. The user's word outranks every mark: "keep"
/// makes it the film's own sound, "commentary" a commentary and nothing else (KP1-R4).
fn kinds_of(
    stream: &Stream,
    described: &BTreeMap<u32, Vec<DescriptionKind>>,
    action: Option<&(AudioOverride, Source)>,
) -> Vec<SoundKind> {
    match action {
        Some((AudioOverride::Keep { .. }, _)) => return Vec::new(),
        Some((AudioOverride::Commentary, _)) => return vec![SoundKind::Commentary],
        Some((AudioOverride::Drop, _)) | None => {}
    }
    let flagged = |kind: SoundKind| match kind {
        SoundKind::Commentary => stream.flags.0 & COMMENTARY_FLAGS != 0,
        SoundKind::AudioDescription => stream.flags.has(Flags::VISUALLY_IMPAIRED),
        SoundKind::MusicOnly | SoundKind::MusicAndEffects => false,
        SoundKind::PictureInPicture => stream.flags.has(Flags::SECONDARY_AUDIO),
        SoundKind::SimplerCopy => stream.flags.has(Flags::DERIVED),
    };
    let words: Vec<SoundKind> =
        described.get(&stream.number).into_iter().flatten().filter_map(|word| described_kind(*word)).collect();
    SoundKind::ALL.into_iter().filter(|kind| flagged(*kind) || words.contains(kind)).collect()
}

/// Whether the disc's flags or TheDiscDB say that the stream is something else than the film's own sound, a simpler
/// copy among them, whatever the user said.
fn is_marked(stream: &Stream, described: &BTreeMap<u32, Vec<DescriptionKind>>) -> bool {
    !kinds_of(stream, described, None).is_empty()
}

/// The track a simpler copy was made from: the nearest earlier sound track of the same language that is no copy itself
/// (KP1-R5); None without one. The codes are compared as `norm_lang` gives them, since a copy has its track's own code.
fn copied_from(title: &Title, stream: &Stream) -> Option<u32> {
    let language = norm_lang(stream.language.as_deref());
    title
        .streams_of(StreamKind::Audio)
        .into_iter()
        .filter(|other| other.number < stream.number && !other.flags.has(Flags::DERIVED))
        .filter(|other| norm_lang(other.language.as_deref()) == language)
        .map(|other| other.number)
        .max()
}

/// The kept tracks that are not the film's own sound, `special` with what each is in scan order, added to `kept`: after
/// all others, in the order of the languages and then of the disc, and each simpler copy right after its track (the
/// what-to-keep design, part 9.4). A copy says what its track is, whoever named that one: it has the first of its own
/// kinds and its track's in the order of `SoundKind::ALL` (KP1-E23, KP1-R7), so only an unmarked copy of the film's own
/// sound has the kind `SimplerCopy`. They get no default and no original flag (KP1-R6). Gives the copies whose track is
/// not kept, which are left out (KP1-R5).
fn add_special(
    title: &Title,
    special: &[(&Stream, Vec<SoundKind>)],
    work: &Wanted,
    facts: &AudioFacts<'_>,
    languages: &TitleLanguages<'_>,
    kept: &mut Vec<AudioTrack>,
) -> Vec<u32> {
    let special_track = |stream: &Stream, kind: Option<SoundKind>| {
        let mut track = track_of(stream, work, facts, languages);
        name_track(&mut track);
        track.kind = kind;
        // A simpler copy is called by its format alone, as before the choices.
        if let Some(kind) = track.kind.filter(|kind| *kind != SoundKind::SimplerCopy) {
            track.name = format!("{} ({})", kind.name(), track.name);
        }
        track
    };
    let (copies, others): (Vec<_>, Vec<_>) =
        special.iter().partition(|(_, kinds)| kinds.contains(&SoundKind::SimplerCopy));
    let mut others: Vec<AudioTrack> =
        others.into_iter().map(|(stream, kinds)| special_track(stream, kinds.first().copied())).collect();
    // A stable sort keeps the disc's order in each language.
    others.sort_by_key(|track| languages.order(track));
    kept.extend(others);
    let mut left_behind = Vec::new();
    // From the last copy to the first, so that two copies of one track stand behind it in the disc's order.
    for (stream, kinds) in copies.into_iter().rev() {
        let from = copied_from(title, stream);
        match kept.iter().position(|track| Some(track.stream) == from) {
            Some(position) => {
                let of_track = kept[position].kind;
                let kind = SoundKind::ALL.into_iter().find(|kind| kinds.contains(kind) || of_track == Some(*kind));
                kept.insert(position + 1, special_track(stream, kind));
            }
            None => left_behind.push(stream.number),
        }
    }
    left_behind
}

/// The language group of a kept stream's attribute 3 (8.6 "Languages"), by the language alone: the original language's
/// codes, English, another chosen language, or no language (no code, a code naming none, or a code of a language that
/// is none of these, kept by an override).
pub(crate) fn group_of(language: Option<&str>, work: &Wanted, languages: &Languages) -> LangGroup {
    match language {
        Some(code) if is_no_language(Some(code)) => LangGroup::NoLanguage,
        Some(code) if work.is_original(code) => LangGroup::Original,
        Some(code) if is_english(code) => LangGroup::English,
        Some(code) if languages.contains(code) => LangGroup::Other,
        _ => LangGroup::NoLanguage,
    }
}

/// A kept stream as a track: its facts, its object from ffprobe's profile only (the ranking's 3.3), the flags and the
/// name filled by `finish` or `add_special`.
fn track_of(stream: &Stream, work: &Wanted, facts: &AudioFacts<'_>, languages: &TitleLanguages<'_>) -> AudioTrack {
    AudioTrack {
        stream: stream.number,
        language: stream.language.clone(),
        group: group_of(stream.language.as_deref(), work, &languages.kept),
        codec: stream.codec.clone(),
        file_codec: stream.file_codec.clone(),
        channels: stream.channels.unwrap_or(0),
        tier: tier(stream.codec.family, stream.bitrate_kbps),
        object: object_audio(facts.ffprobe_profile.get(&stream.number).map(String::as_str)),
        sample_size: stream.sample_size,
        sample_rate: stream.sample_rate,
        bitrate_kbps: stream.bitrate_kbps,
        first_of_language: false,
        name: String::new(),
        default: false,
        original: false,
        kind: None,
    }
}

/// Steps 3 to 5: per language in the order of `Languages::place`, then the tracks without a kept language in one group;
/// in each, "first of its language" set (8.6 "Position"), ranked with `rank_key`, then guarded.
fn rank_and_order(tracks: Vec<AudioTrack>, languages: &TitleLanguages<'_>, first: FirstTrack) -> Vec<AudioTrack> {
    let mut ordered = Vec::with_capacity(tracks.len());
    let mut groups: BTreeMap<(bool, Option<usize>), Vec<AudioTrack>> = BTreeMap::new();
    for track in tracks {
        groups.entry(languages.order(&track)).or_default().push(track);
    }
    for mut members in groups.into_values() {
        let earliest = members.iter().map(|track| track.stream).min();
        for track in &mut members {
            track.first_of_language = Some(track.stream) == earliest;
        }
        members.sort_by_key(|track| rank_key(track, first));
        ordered.extend(guards(members));
    }
    ordered
}

/// Whether a track is in the work's own language: the English group for an English work (TMDb's code "en"), else the
/// Original group, which a work whose language is unknown, "xx" or missing from the ISO 639 table does not have.
fn in_own_language(track: &AudioTrack, work: &Wanted) -> bool {
    let english_work = work.original_two_letter.as_deref().is_some_and(is_english);
    track.group == if english_work { LangGroup::English } else { LangGroup::Original }
}

/// The programme reference of an arrangement, the decision's in the rules from before the choices (8.6 "Content";
/// KP1-R3): the first track of the rule's order in the work's own language, else the first one in a chosen language;
/// None when neither is kept.
fn reference_of(ordered: &[AudioTrack], work: &Wanted, languages: &TitleLanguages<'_>) -> Option<u32> {
    ordered
        .iter()
        .find(|track| in_own_language(track, work))
        .or_else(|| ordered.iter().find(|track| languages.place(track).is_some()))
        .map(|track| track.stream)
}

/// The track that others are measured against (the what-to-keep design, part 9.2): the first of the rule's order in the
/// work's own language, whether that language is kept or not, else the first one in a chosen language; None without
/// either, so never a track without a language. It ranks the tracks that the disc's flags, TheDiscDB and the user do
/// not mark, that are no simpler copy and that the user did not drop. A marked track or a simpler copy that the user
/// said "keep" to stands behind all of these in its language, and one of the own language still before every other
/// language (KP1-E13): what the user only added is not what others are measured against while there is another. While
/// nobody knows the film's own language and the answers name other languages only, the disc's first unmarked track in a
/// language that they do not name stands in for one in the own language (KP4-R2): one in a chosen language could be a
/// lone commentary, and has to be measured against something. It reads neither the checksums nor the verdicts nor the
/// menu, so it gives the same track before and after the measuring; it reads ffprobe's profiles, as the ranking does,
/// which are there before anything is measured. `AudioDecision.reference` is this value but for
/// `Answers::before_choices` (`reference_of`), and `keep::passes` measures against it (`reference_without`).
pub fn reference(title: &Title, work: &Wanted, facts: &AudioFacts<'_>, answers: &Answers) -> Option<u32> {
    reference_without(title, work, facts, answers, &[])
}

/// `reference` as if the title had no streams `without`. MR-4 compares its value without and with the menu's
/// candidates, and `keep::passes` leaves out what MakeMKV removed.
pub(crate) fn reference_without(
    title: &Title,
    work: &Wanted,
    facts: &AudioFacts<'_>,
    answers: &Answers,
    without: &[u32],
) -> Option<u32> {
    let audio = title.streams_of(StreamKind::Audio);
    let languages = TitleLanguages::of(&audio, work, answers);
    let (_, described) = descriptions(title, facts.discdb);
    let overrides = overrides_of(title, facts);
    let ranks = |stream: &Stream| {
        let action = overrides.get(&stream.number);
        !without.contains(&stream.number)
            && !matches!(action, Some((AudioOverride::Drop, _)))
            && kinds_of(stream, &described, action).is_empty()
    };
    let tracks: Vec<(bool, AudioTrack)> = audio
        .iter()
        .filter(|stream| ranks(stream))
        .map(|stream| (is_marked(stream, &described), track_of(stream, work, facts, &languages)))
        .collect();
    if own_language(work).is_none() && !answers.sound_languages.hold_the_own() {
        let not_named = |track: &AudioTrack| {
            !is_no_language(track.language.as_deref()) && languages.place(track).is_none()
        };
        if let Some((_, first)) = tracks.iter().find(|(marked, track)| !marked && not_named(track)) {
            return Some(first.stream);
        }
    }
    // The first of the tracks in the own language, or of those in the other chosen ones, that are marked or are not.
    // The own language is ranked by itself, since one that is not kept has no place of its own in the order.
    let first = |own: bool, marked: bool| {
        let members = tracks.iter().filter(|(mark, track)| {
            *mark == marked && in_own_language(track, work) == own && (own || languages.place(track).is_some())
        });
        let members: Vec<AudioTrack> = members.map(|(_, track)| track.clone()).collect();
        rank_and_order(members, &languages, answers.first_track).first().map(|track| track.stream)
    };
    first(true, false).or_else(|| first(true, true)).or_else(|| first(false, false)).or_else(|| first(false, true))
}

/// 8.10's audio name: the display name of the codec the file holds, the object-based extension, the channel layout
/// (left out when the count is unknown).
fn track_name(codec: &Codec, object: Option<ObjectAudio>, channels: u32) -> String {
    let mut name = codec.display.clone();
    if let Some(object) = object {
        name.push(' ');
        name.push_str(object.as_str());
    }
    if channels > 0 {
        name.push(' ');
        name.push_str(&channel_layout(channels));
    }
    name
}

/// 8.10's name on a track (from the file codec, `AudioTrack.file_codec`), with attribute 7's object for one whose
/// ffprobe profile names none (no profile, or one without a known extension: the spellings are unverified, EXP-06).
fn name_track(track: &mut AudioTrack) {
    track.object = track.object.or(track.codec.object);
    track.name = track_name(&track.file_codec, track.object, track.channels);
}

/// Step 5's flags and 8.10's names on the final order of the film's own sound: the name and the object (`name_track`),
/// the default flag on the very first track, and the original flag on the tracks in the work's own language
/// (`in_own_language`: a work whose original language is unknown, "xx" or missing from the ISO 639 table has none, so
/// none of its tracks gets the flag, 8.6 step 5).
fn finish(mut ordered: Vec<AudioTrack>, work: &Wanted) -> Vec<AudioTrack> {
    for (position, track) in ordered.iter_mut().enumerate() {
        name_track(track);
        track.default = position == 0;
        track.original = in_own_language(track, work);
    }
    ordered
}

/// The language a note names: attribute 3, or "no-language".
fn language_word(track: &AudioTrack) -> &str {
    track.language.as_deref().filter(|code| !is_no_language(Some(*code))).unwrap_or("no-language")
}

/// Step 6's notes and D9's note on the final order, in the spec's bullet order. The tracks of one language are compared
/// with each other (`Languages::place`; those without a kept language as one), not those of one `LangGroup`, since two
/// languages can both be `Other`. English is missed only where it is a chosen language, as it always was before the
/// choices, and a `suspected` stream does not count there (KP1-E9). `against` is given for chosen answers: a lossless
/// track that something speaks against is no better one than the lossy track before it (KP1-E11), and the missing
/// English sound has its own words, since a kept commentary may be in English.
fn notes_of(
    kept: &[AudioTrack],
    languages: &TitleLanguages<'_>,
    suspected: &BTreeSet<u32>,
    against: Option<&Against>,
) -> Vec<Noted> {
    let better = |track: &AudioTrack| track.codec.lossless && !against.is_some_and(|against| against.any(track.stream));
    let mut notes = Vec::new();
    for track in kept {
        if !track.codec.lossless && track.channels <= 2 && !track.first_of_language {
            notes.push(Noted {
                note: Note::PossibleCommentary,
                stream: Some(track.stream),
                detail: format!(
                    "stream {} ({}) is lossy with two channels or fewer and is not the first {} stream on the disc",
                    track.stream,
                    track.name,
                    language_word(track)
                ),
            });
        }
    }
    let mut by_language: Vec<(Option<usize>, Vec<&AudioTrack>)> = Vec::new();
    for track in kept {
        let place = languages.place(track);
        match by_language.iter_mut().find(|(seen, _)| *seen == place) {
            Some((_, members)) => members.push(track),
            None => by_language.push((place, vec![track])),
        }
    }
    for (_, members) in &by_language {
        let top = members[0];
        if top.codec.lossless {
            continue;
        }
        if let Some(lossless) = members.iter().find(|track| better(track) && track.channels < top.channels) {
            notes.push(Noted {
                note: Note::LosslessOriginalAvailable,
                stream: None,
                detail: format!(
                    "the first {} track, stream {} ({}), is lossy while stream {} ({}) is lossless with fewer channels",
                    language_word(top),
                    top.stream,
                    top.name,
                    lossless.stream,
                    lossless.name
                ),
            });
        }
    }
    let has = |group| kept.iter().any(|track| track.group == group && !suspected.contains(&track.stream));
    if languages.kept.contains("eng") && !has(LangGroup::English) && has(LangGroup::Original) {
        let detail = match against {
            Some(_) => "none of the film's own sound that is kept is in English",
            None => "no English audio stream is kept; the original-language audio is",
        };
        notes.push(Noted { note: Note::NoEnglishAudio, stream: None, detail: detail.to_string() });
    }
    for (_, members) in &by_language {
        for (index, track) in members.iter().enumerate() {
            if track.codec.lossless {
                continue;
            }
            let later = members[index + 1..].iter().find(|other| better(other) && other.channels < track.channels);
            if let Some(lossless) = later {
                notes.push(Noted {
                    note: Note::LossyBeforeLossless,
                    stream: Some(track.stream),
                    detail: format!(
                        "stream {} ({}) is lossy and placed before the lossless stream {} ({}), which has fewer channels (D9)",
                        track.stream, track.name, lossless.stream, lossless.name
                    ),
                });
                break;
            }
        }
    }
    notes
}

/// Step 6's gaps in the rules from before the choices, judged on the kept tracks: original_language_missing when the
/// original language is wanted and no kept track is in it; no_wanted_audio when nothing is kept. `chosen_gaps` is the
/// one for chosen answers.
fn gaps(kept: &[AudioTrack], wanted: &Wanted) -> Vec<ReviewReason> {
    let mut reviews = Vec::new();
    if !wanted.original_is_english && !kept.iter().any(|track| track.group == LangGroup::Original) {
        reviews.push(ReviewReason::OriginalLanguageMissing);
    }
    if kept.is_empty() {
        reviews.push(ReviewReason::NoWantedAudio);
    }
    reviews
}

/// Adds `note` for `stream` unless a note of the same kind already names that stream.
fn push_note(notes: &mut Vec<Noted>, note: Note, stream: u32, detail: String) {
    if !notes.iter().any(|noted| noted.note == note && noted.stream == Some(stream)) {
        notes.push(Noted { note, stream: Some(stream), detail });
    }
}

/// The note that a verdict puts on its stream: ad-pattern and note-ad possible_audio_description, note-commentary
/// possible_commentary, and so do commentary and commentary-cross-language where nothing is asked about them (the
/// what-to-keep design, part 9.3); None for the others.
fn verdict_note(stream: u32, verdict: Verdict) -> Option<(Note, String)> {
    let (note, found) = match verdict {
        Verdict::Commentary | Verdict::CommentaryCrossLanguage => {
            (Note::PossibleCommentary, "found the commentary pattern")
        }
        Verdict::AdPattern => (Note::PossibleAudioDescription, "found the audio-description pattern"),
        Verdict::NoteAd => (Note::PossibleAudioDescription, "notes a possible audio description"),
        Verdict::NoteCommentary => (Note::PossibleCommentary, "notes a possible commentary"),
        Verdict::Duplicate | Verdict::ReferenceUnclear | Verdict::Keep | Verdict::NotJudged => return None,
    };
    Some((note, format!("the content rule {found} on stream {stream} ({})", verdict.as_str())))
}

/// Spec 8.6 "Content" with RP7's mapping, in the rules from before the choices. Nothing without a measured reference.
/// Nothing when the decision has no reference (no track in the film's own or a chosen language: nothing to judge, spec
/// 8.6 Content). Verdicts measured against another stream than the decision's `reference` are not applied and raise
/// audio_reference_unclear (spec 15). When D21's veto holds the rule confirms no commentary on the title:
/// audio_reference_unclear and nothing else. Otherwise, for the kept streams in a language (every group but NoLanguage,
/// whose streams are not judged, spec 8.6 Content): reference-unclear raises audio_reference_unclear; commentary and
/// commentary-cross-language raise commentary_detected and drop nothing (D15); ad-pattern and note-ad note
/// possible_audio_description; note-commentary notes possible_commentary; duplicate, keep and not-judged add nothing
/// (D13's drop is by MD5).
fn apply_verdicts(
    facts: &AudioFacts<'_>,
    reference: Option<u32>,
    kept: &[AudioTrack],
    notes: &mut Vec<Noted>,
    reviews: &mut Vec<ReviewReason>,
) {
    let Some(measured) = facts.verdict_reference else {
        return;
    };
    let Some(reference) = reference else {
        return;
    };
    if reference != measured || facts.veto_holds {
        reviews.push(ReviewReason::AudioReferenceUnclear);
        return;
    }
    for (&stream, &verdict) in &facts.verdicts {
        if !kept.iter().any(|track| track.stream == stream && track.group != LangGroup::NoLanguage) {
            continue;
        }
        match verdict {
            Verdict::ReferenceUnclear => reviews.push(ReviewReason::AudioReferenceUnclear),
            Verdict::Commentary | Verdict::CommentaryCrossLanguage => reviews.push(ReviewReason::CommentaryDetected),
            _ => {
                if let Some((note, detail)) = verdict_note(stream, verdict) {
                    push_note(notes, note, stream, detail);
                }
            }
        }
    }
}

/// Where an audio override came from: a remembered decision (spec 5) or the owner's Override tracks (spec 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Remembered,
    Reviewed,
}

/// Scan stream number to override for the title's audio streams: the remembered ones through
/// `remembered::apply_audio`, then the owner's, which win; an override naming a stream that is not audio is ignored.
fn overrides_of(title: &Title, facts: &AudioFacts<'_>) -> BTreeMap<u32, (AudioOverride, Source)> {
    let mut overrides = BTreeMap::new();
    if let Some(entries) = facts.remembered {
        for (stream, action) in apply_audio(entries, &title.streams) {
            overrides.insert(stream, (action.clone(), Source::Remembered));
        }
    }
    if let Some(reviewed) = facts.reviewed {
        let audio = title.streams_of(StreamKind::Audio);
        for (stream, action) in reviewed {
            if audio.iter().any(|candidate| candidate.number == *stream) {
                overrides.insert(*stream, (action.clone(), Source::Reviewed));
            }
        }
    }
    overrides
}

/// The word on each of the title's audio streams that has one, of this job's review before an earlier rip's, with
/// whether it is the user's own. An earlier rip's is not where the rules made its entry (KP4-E19). An entry without a
/// mark does not say who made it, but the rules never wrote "commentary" (KP3-R11).
pub(crate) fn words_of(title: &Title, facts: &AudioFacts<'_>) -> BTreeMap<u32, (AudioOverride, bool)> {
    let marks = audio_marks(facts.remembered.unwrap_or_default(), &title.streams);
    let by_user = |stream: u32, word: &AudioOverride, source: Source| {
        source == Source::Reviewed
            || marks.get(&stream).map_or(*word == AudioOverride::Commentary, |by| *by == By::User)
    };
    let words = overrides_of(title, facts).into_iter();
    words.map(|(stream, (word, source))| (stream, (word.clone(), by_user(stream, &word, source)))).collect()
}

/// The marks of the remembered entries that count, by stream (`AudioDecision.remembered_by`).
fn marks_of(
    title: &Title,
    facts: &AudioFacts<'_>,
    answers: &Answers,
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
) -> Vec<(u32, By)> {
    let entries = facts.remembered.filter(|_| !answers.before_choices).unwrap_or_default();
    let counts = |stream: &u32| matches!(overrides.get(stream), Some((_, Source::Remembered)));
    audio_marks(entries, &title.streams).into_iter().filter(|(stream, _)| counts(stream)).collect()
}

/// Whether the user said "keep" to this stream, in this job's review or for an earlier rip.
fn user_kept(overrides: &BTreeMap<u32, (AudioOverride, Source)>, stream: u32) -> bool {
    matches!(overrides.get(&stream), Some((AudioOverride::Keep { .. }, _)))
}

/// Step 1's outcome with the override: a Keep keeps the stream whatever step 1 says; otherwise step 1's reason stands;
/// a Drop drops a stream step 1 keeps, labelled by where the override came from. The word Commentary says what the
/// stream is, and the answer whether it stays; in the rules from before the choices it drops as a Drop does (KP1-R3).
fn settle(
    rule: Option<AudioDrop>,
    action: Option<&(AudioOverride, Source)>,
    answers: &Answers,
) -> Option<AudioDrop> {
    match (rule, action) {
        (_, Some((AudioOverride::Keep { .. }, _))) => None,
        (Some(why), _) => Some(why),
        (None, Some((AudioOverride::Commentary, _))) if !answers.before_choices => {
            (answers.commentaries == KeepOrLeave::LeaveOut).then_some(AudioDrop::SaidCommentary)
        }
        (None, Some((AudioOverride::Drop | AudioOverride::Commentary, Source::Remembered))) => Some(AudioDrop::Remembered),
        (None, Some((AudioOverride::Drop | AudioOverride::Commentary, Source::Reviewed))) => Some(AudioDrop::Reviewed),
        (None, None) => None,
    }
}

/// Spec 11's Keep orders (0 first): the overridden tracks in (order, rule position) order each take the first free
/// position at or after their order; the other tracks, and a Keep without an order (`Remembered::under`), fill the
/// remaining positions in the rule's order.
fn keep_orders(ordered: Vec<AudioTrack>, overrides: &BTreeMap<u32, (AudioOverride, Source)>) -> Vec<AudioTrack> {
    let total = ordered.len();
    let mut pinned: Vec<(u32, usize, AudioTrack)> = Vec::new();
    let mut free: Vec<AudioTrack> = Vec::new();
    for (index, track) in ordered.into_iter().enumerate() {
        match overrides.get(&track.stream) {
            Some((AudioOverride::Keep { order: Some(order), .. }, _)) => pinned.push((*order, index, track)),
            _ => free.push(track),
        }
    }
    pinned.sort_by_key(|(order, index, _)| (*order, *index));
    let mut pinned = pinned.into_iter().peekable();
    let mut free = free.into_iter();
    let mut out = Vec::with_capacity(total);
    while out.len() < total {
        let position = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let due = pinned.peek().is_some_and(|(order, _, _)| *order <= position);
        let next = if due {
            pinned.next().map(|(_, _, track)| track)
        } else {
            free.next().or_else(|| pinned.next().map(|(_, _, track)| track))
        };
        match next {
            Some(track) => out.push(track),
            None => break,
        }
    }
    out
}

/// Spec 11's Keep default: when an override says `default: true`, the first such track in final order is the default
/// and no other; otherwise step 5's default (the very first track) stands. For chosen answers one of this job counts
/// before one from the remembered file (KP3-E17).
fn override_defaults(
    kept: &mut [AudioTrack],
    overrides: &BTreeMap<u32, (AudioOverride, Source)>,
    answers: &Answers,
) {
    let chosen = kept
        .iter()
        .filter_map(|track| match overrides.get(&track.stream) {
            Some((AudioOverride::Keep { default: true, .. }, source)) => Some((track.stream, *source)),
            _ => None,
        })
        // The first of equals.
        .min_by_key(|(_, source)| !answers.before_choices && *source == Source::Remembered);
    if let Some((chosen, _)) = chosen {
        for track in kept.iter_mut() {
            track.default = track.stream == chosen;
        }
    }
}

/// Spec 8.6's 0.95, or 1.00 (8.8: a review decision sets the confidence it covers) when the title has audio and every
/// audio stream has a remembered or review override.
fn confidence_of(audio: &[&Stream], overrides: &BTreeMap<u32, (AudioOverride, Source)>) -> f64 {
    if !audio.is_empty() && audio.iter().all(|stream| overrides.contains_key(&stream.number)) {
        REMEMBERED_CONFIDENCE
    } else {
        AUDIO_CONFIDENCE
    }
}

#[cfg(test)]
mod tests;
