//! Spec 5's remembered decisions (`<fingerprint>.json`: the TMDb identity and kind; for each title its source file,
//! segment map, duration, role, and its audio and subtitle overrides keyed by the stream's signature) and spec 11's
//! review actions (Set identity, Assign titles, Override tracks, Resolve collision, Remember), RP16: the types, the title
//! match (source file, segment map and duration within 2 s, never the title key) and the override lookups by signature
//! within the matched title. Each remembered title also keeps the list of its scan title's audio and subtitle stream
//! signatures (`RememberedTitle.streams`), and its track overrides apply only to a scan title that lists the same
//! streams (`track_answers`; the owner's ruling of 2026-12-01, the remembered-stream-list design). A
//! remembered or review decision sets the confidence it covers to 1.00 (`lookup::REMEMBERED_CONFIDENCE`, spec 5 and
//! 8.8). A file also says who made each decision, the user or the rules (`By`), and under which answers to the
//! questions on what to keep; a later rip under other answers takes only the user's from it (`Remembered::under`; the
//! what-to-keep design, part 9.1). Persistence is phase 2. Used by the planner (Task 7), the audio and subtitle rules
//! (Tasks 8 and 10), the decision (Task 13) and the job reducer (Task 14).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use crate::codec::Family;
use crate::disc::{same_source, segment_maps_agree, title_source, Disc, Stream, StreamKind, Title, DURATION_MATCH_S};
use crate::folders::{usable, FolderAnswer};
use crate::keep::{Answers, Cuts, Keep};
use crate::lang::Wanted;
use crate::lookup::tmdb::TmdbIdentity;
use crate::review_doc::FileThere;
use crate::settings::{same_path, Settings};
use crate::tracks::audio::{decide_audio, AudioFacts};
use crate::tracks::subtitle::directors_comments;
use crate::tracks::SubtitleRole;

/// A title's role in a remembered or review decision (spec 5; 11 "Assign titles", with an editable edition name). Def: T6. Use: T7, T13.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "role")]
pub enum TitleRole {
    /// The film's feature (its only or main cut).
    Feature,
    /// A named cut (8.4), its edition name as the owner left it; naming::edition_label sanitises and caps it.
    Cut { edition: String },
    /// One or more episodes of a season (8.5; season 0 is the specials season).
    Episodes { season: u32, episodes: Vec<u32> },
    /// Not filed.
    Ignored,
    /// An extra (the what-to-keep design, part 9.5): `plan::PlannedRole::Extra` has its kind and its name. An answer of
    /// the user for one job, never remembered. Def: what-to-keep plan 6, T3.
    Extra,
}

/// One title of a remembered decision (spec 5: "for each title its source file, segment map, duration, role, and its
/// audio and subtitle overrides keyed by the stream's signature"); `dvd_title` is attribute 24, the DVD's identity of a
/// title (Review Focus 1). The overrides are the title's own: a signature names a stream within this title, so two
/// titles of one disc keep their own decisions for streams of one signature. `streams` is the list those signatures
/// were counted over; the overrides apply only to a scan title with the same list (`same_streams`). Def: T6. Use: T6,
/// T13.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RememberedTitle {
    /// Attribute 16 (a Blu-ray's playlist, "00800.mpls"); None on a DVD.
    pub source_file: Option<String>,
    /// Attribute 24 as MakeMKV wrote it ("01"); None on a Blu-ray.
    pub dvd_title: Option<String>,
    /// Attribute 26 as text (it may end in "...").
    pub segment_map: String,
    /// Attribute 9 in seconds.
    pub seconds: u32,
    pub role: TitleRole,
    /// The signatures of the scan title's audio and subtitle streams when the decision was remembered, in scan order
    /// (`stream_list`). None in a file written before the list existed: its overrides then apply by signature with no
    /// check, as they always did, and the key is not written. The remembered-stream-list design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub streams: Option<Vec<StreamSignature>>,
    /// The title's audio overrides by signature, in the order Remember wrote them (`apply_audio` reads them for the scan
    /// title `matched_titles` matched to this one).
    pub audio: Vec<AudioOverrideEntry>,
    /// The title's subtitle overrides by signature (`apply_subtitles`).
    pub subtitles: Vec<SubtitleOverrideEntry>,
}

/// A stream's signature (spec 5): kind, language, codec family, channels, position among identical streams (0-based). Def: T6. Use: T8, T10, T13.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct StreamSignature {
    /// Attribute 1.
    pub kind: StreamKind,
    /// Attribute 3 lower-cased (`Stream.language`); None when absent.
    pub language: Option<String>,
    /// The codec family of attributes 5, 6 and 7 (`Stream.codec.family`).
    pub codec: Family,
    /// Attribute 14.
    pub channels: Option<u32>,
    /// How many earlier streams of the title share the four fields above.
    pub position: u32,
}

/// An audio override (spec 11 "Override tracks": keep with order and default, drop, or mark as commentary). Def: T6.
/// Use: T8, T13, T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "action")]
pub enum AudioOverride {
    /// Not kept.
    Drop,
    /// Kept at `order` among the kept audio tracks (0 first); the default track when `default`. An `order` of None,
    /// which is never in a file, leaves the track where the rules place it (`Remembered::under`, KP3-R14).
    Keep {
        #[serde(deserialize_with = "a_place")]
        order: Option<u32>,
        default: bool,
    },
    /// Marked as commentary (spec 11): it says what the track is, and the general answer for commentaries whether it is
    /// kept (the what-to-keep design, part 5.1). In the rules from before the choices it is dropped.
    Commentary,
}

/// A subtitle override (spec 11: keep with a role, drop, or mark as commentary). Def: T6. Use: T10, T13, T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", tag = "action")]
pub enum SubtitleOverride {
    /// Not kept.
    Drop,
    /// Kept in this role, whatever its language: the user's word for this disc comes before the general answers (the
    /// what-to-keep design, part 9.1).
    Keep { role: SubtitleRole },
    /// Marked as commentary: it says what the track is, and the general answers for languages and special subtitles
    /// whether it is kept (the what-to-keep design, part 5.2). In the rules from before the choices it is dropped.
    Commentary,
}

/// Reads the place of a "keep", which every file and every answer has to give: without one it is refused.
fn a_place<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    <u32 as serde::Deserialize>::deserialize(deserializer).map(Some)
}

/// Who made a remembered decision (the what-to-keep design, part 9.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// The user, with an answer or by approving what was asked. It counts for every later rip of the disc.
    User,
    /// The rules, from the answers of that time. It counts only as long as those answers stay the same.
    Rules,
}

/// One remembered audio override: the stream's signature and the action, flattened into one JSON object
/// (`{"signature": {...}, "action": "keep", "order": 1, "default": true}`). A list, not a map: serde_json writes no map
/// keyed by a struct. Spec 5. Def: T6. Use: T8, T13.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AudioOverrideEntry {
    pub signature: StreamSignature,
    #[serde(flatten)]
    pub action: AudioOverride,
    /// Who decided it. None, and not written, in the file of a job without a group of answers on what to keep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
}

/// The same for subtitles. Spec 5. Def: T6. Use: T10, T13.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SubtitleOverrideEntry {
    pub signature: StreamSignature,
    #[serde(flatten)]
    pub action: SubtitleOverride,
    /// Who decided it, as for sound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
}

/// The remembered-decisions file (spec 5): the TMDb identity (its `kind` is the kind; no second field) and the titles,
/// each with its own track overrides. `by` and `keep` say who chose the titles and which answers held then; a file from
/// before the questions on what to keep has neither, and no mark on its entries (`under` reads one; the what-to-keep
/// design, part 9.1). Round-trips through serde_json (`a_remembered_file_round_trips_through_json`). Def: T6. Use: T7,
/// T13, T15.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Remembered {
    /// The disc's fingerprint (spec 5), the file's name.
    pub fingerprint: String,
    pub tmdb: TmdbIdentity,
    pub titles: Vec<RememberedTitle>,
    /// Who chose `titles` and their roles. None in a file without a group, and also in one with a group whose list came
    /// from a file without a mark: nobody knows who chose it, and `titles_apply` judges it so (KP3-E13).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<By>,
    /// The group of answers the file was made under, as that job's settings held it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<Keep>,
}

/// Spec 11 "Resolve collision": the action. `CollisionAnswer` ties it to the path it answers. Def: T6. Use: T13.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Collision {
    /// Keep both: the new file gets a distinguishing label such as `- 2160p 2`.
    KeepBoth,
    /// Replace the existing file after an explicit confirmation (it is moved into the job's staging folder and kept).
    Replace,
    /// Discard the job.
    Discard,
}

impl Collision {
    /// The spec spelling, as serde writes it: "keep_both", "replace", "discard". Spec 11.
    pub fn as_str(self) -> &'static str {
        match self {
            Collision::KeepBoth => "keep_both",
            Collision::Replace => "replace",
            Collision::Discard => "discard",
        }
    }

    /// The three actions in spec 11's order.
    pub const ALL: [Collision; 3] = [Collision::KeepBoth, Collision::Replace, Collision::Discard];
}

impl FromStr for Collision {
    type Err = String;

    /// Only the three spec spellings. Spec 11.
    fn from_str(text: &str) -> Result<Collision, String> {
        Collision::ALL
            .into_iter()
            .find(|collision| collision.as_str() == text)
            .ok_or_else(|| format!("'{text}' is not a collision action (keep_both, replace or discard)"))
    }
}

/// One answer of spec 11's Resolve collision: the final path the owner was shown colliding with a library file (the
/// decision's plain final path, `NamedPath.path`, without the keep-both label) and the action confirmed for it. Keep
/// both and Replace resolve the collision of that path only: a decision that builds another path (after Set identity, a
/// new edition or season, or a library change) raises `path_collision` again (spec 7: a file the job did not create is
/// never overwritten without its own confirmation). Discard discards the job whatever the path. Spec 7, 11. Def: PR #3
/// review (F5). Use: T13, T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CollisionAnswer {
    /// The colliding final path as shown, compared whole, case-insensitively and separators aside (spec 7's Windows
    /// shares).
    pub path: String,
    pub action: Collision,
    /// The file that was shown at the path, which `Replace` is for: another one that has its place by then is not
    /// moved aside (RP-E83). None, and not written, for the other actions, where the file could not be read, and in the
    /// answers of an older program. Without it `Replace` is for any file at the path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileThere>,
}

/// The signature of `streams[index]` (position counts earlier streams with the same kind, language, codec and channels).
/// `index` must be below `streams.len()`: callers pass a title's own stream list and an index into it. Spec 5. Def: T6.
/// Use: T6, T8, T10, T13.
pub fn signature(streams: &[Stream], index: usize) -> StreamSignature {
    let stream = &streams[index];
    let identical = |other: &&Stream| {
        other.kind == stream.kind
            && other.language == stream.language
            && other.codec.family == stream.codec.family
            && other.channels == stream.channels
    };
    StreamSignature {
        kind: stream.kind,
        language: stream.language.clone(),
        codec: stream.codec.family,
        channels: stream.channels,
        position: streams[..index].iter().filter(identical).count() as u32,
    }
}

/// The signatures of the audio and subtitle streams of `streams`, in order: the list a remembered title keeps
/// (`RememberedTitle.streams`). Video streams are not listed. Spec 5; the remembered-stream-list design.
pub fn stream_list(streams: &[Stream]) -> Vec<StreamSignature> {
    (0..streams.len())
        .filter(|&index| matches!(streams[index].kind, StreamKind::Audio | StreamKind::Subtitles))
        .map(|index| signature(streams, index))
        .collect()
}

/// Whether `remembered`'s track overrides were given for the streams `streams` lists: true when it keeps no list (a
/// file written before the list existed); else whether its list and `stream_list(streams)` hold the same signatures,
/// whatever their order. A signature carries its position among identical streams, so this asks whether every kind,
/// language, codec and channel count has as many streams as before: a stream missing, a stream added and a stream of
/// another signature all differ, and the same streams in another order do not, since each override would still land
/// on a stream of its own signature. Spec 5; the remembered-stream-list design (call S1).
pub fn same_streams(remembered: &RememberedTitle, streams: &[Stream]) -> bool {
    let Some(list) = &remembered.streams else {
        return true;
    };
    let mut then = list.clone();
    let mut now = stream_list(streams);
    then.sort();
    now.sort();
    then == now
}

/// Stream number to action for every stream of `kind` among `streams` whose signature has an entry (the first entry with
/// that signature); streams of other kinds are never looked up, so an entry whose signature names another kind is
/// never applied.
fn by_signature<'a, A>(entries: &[(&'a StreamSignature, &'a A)], streams: &[Stream], kind: StreamKind) -> BTreeMap<u32, &'a A> {
    let mut out = BTreeMap::new();
    for (index, stream) in streams.iter().enumerate() {
        if stream.kind != kind {
            continue;
        }
        let wanted = signature(streams, index);
        if let Some(entry) = entries.iter().find(|entry| *entry.0 == wanted) {
            out.insert(stream.number, entry.1);
        }
    }
    out
}

/// Stream number to override for every stream whose signature has an entry. `overrides` is one title's list: the
/// `RememberedTitle.audio` of the remembered title `matched_titles` matched to the scan title whose streams these are.
/// Only the audio streams of `streams` are looked up. Spec 5, 11. Def: T6. Use: T8.
pub fn apply_audio<'a>(overrides: &'a [AudioOverrideEntry], streams: &[Stream]) -> BTreeMap<u32, &'a AudioOverride> {
    let entries: Vec<(&StreamSignature, &AudioOverride)> =
        overrides.iter().map(|entry| (&entry.signature, &entry.action)).collect();
    by_signature(&entries, streams, StreamKind::Audio)
}

/// The same for subtitles, over the matched title's `RememberedTitle.subtitles`: only the subtitle streams of `streams`
/// are looked up. Spec 5, 11. Def: T6. Use: T10.
pub fn apply_subtitles<'a>(overrides: &'a [SubtitleOverrideEntry], streams: &[Stream]) -> BTreeMap<u32, &'a SubtitleOverride> {
    let entries: Vec<(&StreamSignature, &SubtitleOverride)> =
        overrides.iter().map(|entry| (&entry.signature, &entry.action)).collect();
    by_signature(&entries, streams, StreamKind::Subtitles)
}

/// Stream number to the mark of its entry, for every stream that `apply_audio` gives an override whose entry has one.
/// The what-to-keep design, part 9.1.
pub fn audio_marks(overrides: &[AudioOverrideEntry], streams: &[Stream]) -> BTreeMap<u32, By> {
    let entries: Vec<(&StreamSignature, &Option<By>)> =
        overrides.iter().map(|entry| (&entry.signature, &entry.by)).collect();
    marked(by_signature(&entries, streams, StreamKind::Audio))
}

/// The same for the streams that `apply_subtitles` gives an override.
pub fn subtitle_marks(overrides: &[SubtitleOverrideEntry], streams: &[Stream]) -> BTreeMap<u32, By> {
    let entries: Vec<(&StreamSignature, &Option<By>)> =
        overrides.iter().map(|entry| (&entry.signature, &entry.by)).collect();
    marked(by_signature(&entries, streams, StreamKind::Subtitles))
}

/// The streams whose entry has a mark, with it.
fn marked(entries: BTreeMap<u32, &Option<By>>) -> BTreeMap<u32, By> {
    entries.into_iter().filter_map(|(stream, by)| Some((stream, (*by)?))).collect()
}

/// The remembered title is this scan title: `disc::same_source(&title_source(rem.source_file, rem.dvd_title), &title.source())`
/// (source file on a Blu-ray; on a DVD, both source files None, attribute 24 equal as numbers), `disc::segment_maps_agree`,
/// and duration within `disc::DURATION_MATCH_S`; never by title key. A scan title without a duration, or a remembered
/// title with neither a source file nor attribute 24, never matches. Def: T6. Use: T6, T7.
pub fn match_title(remembered: &RememberedTitle, title: &Title) -> bool {
    let source = title_source(remembered.source_file.as_deref(), remembered.dvd_title.as_deref());
    same_source(&source, &title.source())
        && segment_maps_agree(&remembered.segment_map, &title.segment_map)
        && title.seconds.map_or(false, |seconds| seconds.abs_diff(remembered.seconds) <= DURATION_MATCH_S)
}

/// Every scan title matched to a remembered title, title number to that remembered title (a remembered title is used
/// once). The scan's titles are taken in number order, each given the first remembered title not yet used that matches
/// it. The matched title's `audio` and `subtitles` are the overrides `apply_audio` and `apply_subtitles` apply to that
/// scan title, when it lists the streams they were remembered for (`track_answers`). Spec 5, 6.1 step 2 ("A new job
/// applies any remembered decisions"). Def: PR #3 review (F10). Use: T7, T13, phase 2.
pub fn matched_titles<'a>(remembered: &'a Remembered, disc: &Disc) -> BTreeMap<u32, &'a RememberedTitle> {
    let mut used = vec![false; remembered.titles.len()];
    let mut out = BTreeMap::new();
    for (&number, title) in &disc.titles {
        let found = (0..remembered.titles.len()).find(|&at| !used[at] && match_title(&remembered.titles[at], title));
        if let Some(at) = found {
            used[at] = true;
            out.insert(number, &remembered.titles[at]);
        }
    }
    out
}

/// Every scan title matched to a remembered title, title number to role (`matched_titles`' roles). Spec 5, 6.1 step 2.
/// Def: T6. Use: T7.
pub fn apply_titles<'a>(remembered: &'a Remembered, disc: &Disc) -> BTreeMap<u32, &'a TitleRole> {
    matched_titles(remembered, disc).into_iter().map(|(number, title)| (number, &title.role)).collect()
}

/// What a remembered decision gives a scan title's tracks (spec 5; the remembered-stream-list design).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrackAnswers<'a> {
    /// No remembered title is matched to the scan title: there is nothing to apply.
    Unmatched,
    /// The matched remembered title was remembered for another list of streams: its track overrides are not applied,
    /// and the title is held with `ReviewReason::RememberedStreamsDiffer`.
    Differ,
    /// The matched remembered title, whose `audio` and `subtitles` apply to the scan title's streams.
    Given(&'a RememberedTitle),
}

/// The track answers `remembered` gives scan title `title` of `disc`: the remembered title `matched_titles` matches to
/// it, `Given` when the scan title lists the streams it was remembered for (`same_streams`) or when it holds no track
/// answer at all (an ignored title, or one remembered without a decision: nothing could land on another stream, so
/// there is nothing to hold the job for), else `Differ`; `Unmatched` without a matched title or when the scan has no
/// such title. The one place a remembered title's track
/// overrides are taken from: the title's role still applies when the list differs (`apply_titles`), since titles are
/// matched by source, segment map and duration. Spec 5; the remembered-stream-list design.
pub fn track_answers<'a>(remembered: &'a Remembered, disc: &Disc, title: u32) -> TrackAnswers<'a> {
    let (Some(found), Some(scanned)) = (matched_titles(remembered, disc).remove(&title), disc.titles.get(&title)) else {
        return TrackAnswers::Unmatched;
    };
    let no_answers = found.audio.is_empty() && found.subtitles.is_empty();
    if no_answers || same_streams(found, &scanned.streams) {
        TrackAnswers::Given(found)
    } else {
        TrackAnswers::Differ
    }
}

/// The signatures of the tracks of `scanned` that the rules from before the choices leave out by the scan alone: a
/// sound track for a flag, as a copy or for its language, a subtitle track that a DVD marks as the makers' comments.
/// Where a file without marks keeps one of these, the user kept it (the what-to-keep design, plan 3, KP3-R11).
fn left_out_before(scanned: &Title, work: &Wanted) -> BTreeSet<StreamSignature> {
    let before = Answers::before_choices(&Settings::default());
    let sound = decide_audio(scanned, work, &AudioFacts::default(), &before);
    let left_out = |stream: &Stream| match stream.kind {
        StreamKind::Audio => sound.dropped.iter().any(|(number, _)| *number == stream.number),
        StreamKind::Subtitles => scanned.dvd_title.is_some() && directors_comments(stream.flags),
        _ => false,
    };
    (0..scanned.streams.len())
        .filter(|&index| left_out(&scanned.streams[index]))
        .map(|index| signature(&scanned.streams, index))
        .collect()
}

impl RememberedTitle {
    /// The title with the user's entries alone, each marked. `scanned` is the scan title it is matched to, if any. Of
    /// the entries without a mark "commentary" is the user's, since the rules never write it, and so is a "keep" on a
    /// track of `left_out_before` (KP3-R11). The rules write the default at the first place alone. So there it is
    /// taken as theirs (KP3-R14), and behind it the default is the user's, and the entry with it (KP3-E15).
    fn of_the_user(&self, scanned: Option<&Title>, work: &Wanted) -> RememberedTitle {
        let left_out = scanned.map(|scanned| left_out_before(scanned, work)).unwrap_or_default();
        let mut own = self.clone();
        own.audio.retain_mut(|entry| {
            let by_user = match (entry.by, &mut entry.action) {
                (Some(by), _) => by == By::User,
                (None, AudioOverride::Commentary) => true,
                (None, AudioOverride::Keep { order, default }) => {
                    *default &= order.is_some_and(|order| order > 0);
                    *default || left_out.contains(&entry.signature)
                }
                (None, AudioOverride::Drop) => false,
            };
            entry.by = Some(By::User);
            by_user
        });
        own.subtitles.retain_mut(|entry| {
            let by_user = match (entry.by, &entry.action) {
                (Some(by), _) => by == By::User,
                (None, SubtitleOverride::Commentary) => true,
                (None, SubtitleOverride::Keep { .. }) => left_out.contains(&entry.signature),
                (None, SubtitleOverride::Drop) => false,
            };
            entry.by = Some(By::User);
            by_user
        });
        own
    }
}

impl Remembered {
    /// Whether a job under `now` reads the file whole: always in the rules from before the choices, else when `now` are
    /// the answers the file was made under, those of today's rules for a file without a group. Where the first language
    /// stands in its list is no difference (`Answers::in_the_rules_order`, KP3-E31), and neither is the answer about
    /// the extras: a file never holds one (KP6-R10), and its titles are the same under both answers (KP6-E9).
    fn is_whole(&self, now: &Answers) -> bool {
        let then = match &self.keep {
            Some(keep) => keep.answers().ok(),
            None => Some(Answers::before_choices(&Settings::default())),
        };
        let same = |then: Answers| {
            let then = Answers { before_choices: false, extras: now.extras, ..then };
            then.in_the_rules_order() == now.clone().in_the_rules_order()
        };
        now.before_choices || then.is_some_and(same)
    }

    /// The file with the user's entries alone, each marked (`RememberedTitle::of_the_user`). The titles, their roles
    /// and their lists of streams stay, so an entry still applies to the track it was made for.
    pub(crate) fn of_the_user(&self, disc: &Disc, work: &Wanted) -> Remembered {
        let matched = matched_titles(self, disc);
        let scan_of = |title: &RememberedTitle| {
            let found = matched.iter().find(|(_, remembered)| std::ptr::eq(**remembered, title));
            found.and_then(|(number, _)| disc.titles.get(number))
        };
        let titles = self.titles.iter().map(|title| title.of_the_user(scan_of(title), work)).collect();
        Remembered { titles, ..self.clone() }
    }

    /// The file as a job under the answers `now` reads it (the what-to-keep design, part 9.1): whole when `now` is
    /// `before_choices` or equals the answers of the file's `keep` (without one, those of today's rules), the mark and
    /// the place of the first language in its list aside; else the user's entries alone (KP3-R11), a "keep" without its
    /// place (KP3-R14). `work` is `Plan.wanted`.
    pub fn under(&self, now: &Answers, disc: &Disc, work: &Wanted) -> Cow<'_, Remembered> {
        if self.is_whole(now) {
            return Cow::Borrowed(self);
        }
        let mut own = self.of_the_user(disc, work);
        for entry in own.titles.iter_mut().flat_map(|title| &mut title.audio) {
            if let AudioOverride::Keep { order, .. } = &mut entry.action {
                *order = None;
            }
        }
        Cow::Owned(own)
    }

    /// Whether the file settles the subtitles of scan title `title` for a job under `now` that has no answer of its own
    /// about them (`SubtitleFacts.settled`; the what-to-keep design, plan 3, KP3-E23). It does when it is read whole
    /// and has track answers that apply to the title (`track_answers`): the user approved the job that wrote it, and a
    /// track without an entry was left out by the same marks under the same answers. A title without any track answer
    /// was not filed by that job, so nobody approved its tracks. False for a job from before the choices, and for a
    /// file from before them: it has an entry for every track, so a track without one was not on its job's list.
    pub fn settles_subtitles(&self, now: &Answers, disc: &Disc, title: u32) -> bool {
        let applies = match track_answers(self, disc, title) {
            TrackAnswers::Given(found) => !(found.audio.is_empty() && found.subtitles.is_empty()),
            TrackAnswers::Unmatched | TrackAnswers::Differ => false,
        };
        applies && self.keep.is_some() && !now.before_choices && self.is_whole(now)
    }

    /// Whether a job under `now` takes the file's list of titles: true for a file that is whole and for a list by
    /// `User`, false for one by `Rules`. For a list without a mark: false when `cuts` is not `Every` and two or more of
    /// its titles are the feature or a cut, since the rules may have kept them all (KP3-R11). A file with a group can
    /// hold such a list too: a job took it from a file without a mark, and it is judged the same way (KP3-E13).
    pub fn titles_apply(&self, now: &Answers) -> bool {
        let version = |title: &&RememberedTitle| matches!(title.role, TitleRole::Feature | TitleRole::Cut { .. });
        self.is_whole(now)
            || match self.by {
                Some(by) => by == By::User,
                None => now.cuts == Cuts::Every || self.titles.iter().filter(version).count() < 2,
            }
    }
}

/// One title of the owner's Assign titles: the scan title number and its role, flattened into one JSON object
/// (`{"title": 3, "role": "episodes", "season": 3, "episodes": [12, 13]}`). Spec 11. Def: T6. Use: T7, T13, T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TitleOverrideEntry {
    /// The scan title number (the key).
    pub title: u32,
    #[serde(flatten)]
    pub role: TitleRole,
}

/// One track of the owner's Override tracks: the scan title and stream numbers and the action, flattened into one JSON
/// object (`{"title": 0, "stream": 1, "action": "keep", "order": 0, "default": true}`). Spec 11. Def: T6. Use: T13, T14.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AudioTrackOverride {
    /// The scan title number (the first key).
    pub title: u32,
    /// The scan stream number within that title (the second key; `Stream.number` restarts in every title).
    pub stream: u32,
    #[serde(flatten)]
    pub action: AudioOverride,
}

/// The same for subtitles. Spec 11. Def: T6. Use: T13.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SubtitleTrackOverride {
    /// The scan title number (the first key).
    pub title: u32,
    /// The scan stream number within that title (the second key).
    pub stream: u32,
    #[serde(flatten)]
    pub action: SubtitleOverride,
}

/// What the user said of tracks that stood so already, such as "Keep it." for one that is kept, in the form of the
/// answers that would say it (RP-E82). It asks for nothing new, so an entry counts only where all else would make
/// something else of its track: then the track is decided by it (`decision::decide`). The place of a "keep" is the one
/// that the track had, and is not read. Use: `Overrides.stays`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Stays {
    /// One entry per scan title and stream, sorted by both, as in `Overrides`.
    pub audio: Vec<AudioTrackOverride>,
    pub subtitles: Vec<SubtitleTrackOverride>,
}

impl Stays {
    pub fn is_empty(&self) -> bool {
        *self == Stays::default()
    }

    /// The entries of the scan title `title`, by its stream numbers.
    pub fn audio_of(&self, title: u32) -> BTreeMap<u32, AudioOverride> {
        let own = self.audio.iter().filter(|entry| entry.title == title);
        own.map(|entry| (entry.stream, entry.action.clone())).collect()
    }

    pub fn subtitles_of(&self, title: u32) -> BTreeMap<u32, SubtitleOverride> {
        let own = self.subtitles.iter().filter(|entry| entry.title == title);
        own.map(|entry| (entry.stream, entry.action.clone())).collect()
    }
}

/// The owner's review decisions on one job (spec 11 Set identity, Assign titles, Override tracks, Resolve collision); each
/// sets the confidence it covers to 1.00 (8.8). Assign titles and Override tracks are lists of entries keyed by the scan's
/// title number (and stream number) of this job, sorted by those keys, one entry per key: lists, not integer-keyed maps,
/// because `Event::ReviewApproved` carries them inside an internally tagged enum, whose buffered content cannot give an
/// integer map key (the interfaces' "Keyed collections"). Def: T6. Use: T7, T13, T14.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Overrides {
    /// Set identity.
    pub identity: Option<TmdbIdentity>,
    /// The season review asked for (8.5) when the plan has none.
    pub season: Option<u32>,
    /// Assign titles: one entry per title, sorted by title number.
    pub titles: Vec<TitleOverrideEntry>,
    /// Override tracks: one entry per scan title and stream, sorted by title, then stream.
    pub audio: Vec<AudioTrackOverride>,
    pub subtitles: Vec<SubtitleTrackOverride>,
    /// Resolve collision: one answer per colliding final path the owner was shown, sorted by path (a list of entries,
    /// as the other keyed collections here).
    pub collision: Vec<CollisionAnswer>,
    /// Which folder of the library the film or show goes in (LF-R1). None, and not written, until the user says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<FolderAnswer>,
    /// The tracks that the user said to leave as they stood. Not written when there are none. A track can have an
    /// answer of an earlier round too, and then the entry here is the later word (`merged`).
    #[serde(skip_serializing_if = "Stays::is_empty")]
    pub stays: Stays,
}

/// The keys of an answers object, in the order the refusal names them (phase 3 design, part 6.4). Def: P3-T2. Use: P3-T7,
/// P3-T8.
pub const OVERRIDE_KEYS: [&str; 8] =
    ["identity", "season", "titles", "audio", "subtitles", "collision", "folder", "stays"];

/// Reads an answers object arriving as JSON over a pipe: strictly, so a misspelt key is refused naming it rather than
/// ignored (a key left out is the empty answer), and any other defect is refused with serde's text. Each of these
/// refusals starts "overrides: ". A folder that is never filed into has `usable`'s refusal (LF-R2). Phase 3 design,
/// part 6.4. Def: P3-T2. Use: P3-T7, P3-T8.
pub fn overrides_from_value(value: &serde_json::Value) -> Result<Overrides, String> {
    let object = value.as_object().ok_or_else(|| "overrides: not an object".to_string())?;
    if let Some(key) = object.keys().find(|key| !OVERRIDE_KEYS.contains(&key.as_str())) {
        return Err(format!("overrides: unknown key {key:?} ({})", OVERRIDE_KEYS.join(", ")));
    }
    let overrides: Overrides =
        serde_json::from_value(value.clone()).map_err(|error| format!("overrides: {error}"))?;
    if let Some(FolderAnswer::Use(name)) = &overrides.folder {
        usable(name)?;
    }
    Ok(overrides)
}

/// The entries of `earlier` and `later` with one entry per key: a `later` entry replaces the `earlier` one with the same
/// key (`same` says when two keys are one), the rest are kept, and the result is sorted by `key`.
fn merge_entries<T: Clone, K: Ord>(earlier: &[T], later: &[T], key: impl Fn(&T) -> K, same: impl Fn(&T, &T) -> bool) -> Vec<T> {
    let mut merged: Vec<T> = earlier.iter().filter(|old| !later.iter().any(|new| same(old, new))).cloned().collect();
    merged.extend(later.iter().cloned());
    merged.sort_by_key(key);
    merged
}

impl Overrides {
    /// The role the owner's Assign titles gives scan title `title`, if it names it. Spec 11. Def: T6. Use: T13.
    pub fn title_role(&self, title: u32) -> Option<&TitleRole> {
        self.titles.iter().find(|entry| entry.title == title).map(|entry| &entry.role)
    }

    /// The owner's audio overrides of scan title `title` by scan stream number (the form `AudioFacts.reviewed` takes);
    /// None when no entry names the title. Spec 11. Def: T6. Use: T13.
    pub fn audio_of(&self, title: u32) -> Option<BTreeMap<u32, AudioOverride>> {
        let streams: BTreeMap<u32, AudioOverride> = self
            .audio
            .iter()
            .filter(|entry| entry.title == title)
            .map(|entry| (entry.stream, entry.action.clone()))
            .collect();
        (!streams.is_empty()).then_some(streams)
    }

    /// Whether the owner's Resolve collision discarded the job (any answer is Discard). Spec 11. Def: PR #3 review (F5).
    /// Use: T13.
    pub fn discards(&self) -> bool {
        self.collision.iter().any(|answer| answer.action == Collision::Discard)
    }

    /// The action the owner confirmed for the colliding final path `path` (compared whole, case-insensitively,
    /// separators and a trailing separator aside, `settings::same_path`); None when no answer names it.
    /// Spec 7, 11. Def: PR #3 review (F5). Use: T13.
    pub fn collision_for(&self, path: &str) -> Option<Collision> {
        self.collision_answer(path).map(|answer| answer.action)
    }

    /// The same with the file that it is for. Use: the engine's File step.
    pub fn collision_answer(&self, path: &str) -> Option<&CollisionAnswer> {
        self.collision.iter().find(|answer| same_path(&answer.path, path))
    }

    /// The answers after a later round: `later`'s identity and season when it has them, and each of its entries replacing the
    /// earlier entry for the same thing (titles by title, audio and subtitles by title and stream, collision by
    /// `settings::same_path`), the rest kept, every list sorted by its key. A title whose later audio answers hold a
    /// `Keep { default: true }` has one default: each earlier audio entry of that title with `default: true` becomes
    /// `default: false`, kept at its order (final review, K-I1). A later identity drops an earlier folder, which was
    /// picked for another film or show, unless the earlier answers name the same identity (LF-R8): without one they
    /// cannot tell which film or show it was picked for. Phase 3 design, part 6.4. Def: P3-T2. Use: P3-T7, P3-T8.
    ///
    /// What the user said to leave as it stood is merged in the same way. A later answer to such a track ends it. The
    /// other way round both are kept, since the answer can say more, such as the place: the later word then counts only
    /// where the answer does not give it. A later "default" counts the same in both lists (RP-E82).
    pub fn merged(&self, later: &Overrides) -> Overrides {
        // The track of each title that plays first by the later answers. One that says something new counts before one
        // that stood so.
        let first: BTreeMap<u32, u32> = later
            .stays
            .audio
            .iter()
            .chain(&later.audio)
            .filter(|entry| matches!(entry.action, AudioOverride::Keep { default: true, .. }))
            .map(|entry| (entry.title, entry.stream))
            .collect();
        let without_first = |entries: &[AudioTrackOverride]| {
            let mut entries = entries.to_vec();
            for entry in &mut entries {
                let is_another = first.get(&entry.title).is_some_and(|stream| *stream != entry.stream);
                if let AudioOverride::Keep { default, .. } = &mut entry.action {
                    *default &= !is_another;
                }
            }
            entries
        };
        let same_sound = |a: &AudioTrackOverride, b: &AudioTrackOverride| (a.title, a.stream) == (b.title, b.stream);
        let same_subtitles =
            |a: &SubtitleTrackOverride, b: &SubtitleTrackOverride| (a.title, a.stream) == (b.title, b.stream);
        let mut earlier_stays =
            Stays { audio: without_first(&self.stays.audio), subtitles: self.stays.subtitles.clone() };
        earlier_stays.audio.retain(|entry| !later.audio.iter().any(|answer| same_sound(answer, entry)));
        earlier_stays.subtitles.retain(|entry| !later.subtitles.iter().any(|answer| same_subtitles(answer, entry)));
        let same_work = later.identity.is_none() || later.identity == self.identity;
        let earlier_folder = self.folder.as_ref().filter(|_| same_work);
        Overrides {
            identity: later.identity.clone().or_else(|| self.identity.clone()),
            season: later.season.or(self.season),
            titles: merge_entries(&self.titles, &later.titles, |e| e.title, |a, b| a.title == b.title),
            audio: merge_entries(&without_first(&self.audio), &later.audio, |e| (e.title, e.stream), same_sound),
            subtitles: merge_entries(&self.subtitles, &later.subtitles, |e| (e.title, e.stream), same_subtitles),
            collision: merge_entries(&self.collision, &later.collision, |e| e.path.clone(), |a, b| same_path(&a.path, &b.path)),
            folder: later.folder.as_ref().or(earlier_folder).cloned(),
            stays: Stays {
                audio: merge_entries(&earlier_stays.audio, &later.stays.audio, |e| (e.title, e.stream), same_sound),
                subtitles: merge_entries(
                    &earlier_stays.subtitles,
                    &later.stays.subtitles,
                    |e| (e.title, e.stream),
                    same_subtitles,
                ),
            },
        }
    }

    /// Whether the answers ask for nothing new: what the user leaves as it stands changes nothing alone. A filed job is
    /// not filed again for that (RP-E82). Use: `review_doc::answers_given`, the
    /// engine's `refinalise` and `remember_answers`.
    pub fn ask_nothing_new(&self) -> bool {
        Overrides { stays: Stays::default(), ..self.clone() }.is_empty()
    }

    /// The answers without the folder, which says where the film or show goes and nothing about the disc: a `folder`
    /// answer alone is no decision to remember for the disc (LF-R12).
    pub fn about_the_disc(&self) -> Overrides {
        Overrides { folder: None, ..self.clone() }
    }

    /// Whether the answers change the plan (T34-R6, T43-R16): they hold an identity, a season or at least one title
    /// role, so the plan is made again with the plan the titles were ripped by (`plan::PlanInputs.earlier`). Def: phase
    /// 3 pull request 4, phase 4 pull request 3.
    pub fn change_the_plan(&self) -> bool {
        self.identity.is_some() || self.season.is_some() || !self.titles.is_empty()
    }

    /// Whether no answer is given (equal to `Overrides::default()`). Phase 3 design, part 6.4. Def: P3-T2. Use: P3-T7, P3-T8.
    pub fn is_empty(&self) -> bool {
        *self == Overrides::default()
    }

    /// The same for subtitles (`SubtitleFacts.reviewed`). Spec 11. Def: T6. Use: T13.
    pub fn subtitles_of(&self, title: u32) -> Option<BTreeMap<u32, SubtitleOverride>> {
        let streams: BTreeMap<u32, SubtitleOverride> = self
            .subtitles
            .iter()
            .filter(|entry| entry.title == title)
            .map(|entry| (entry.stream, entry.action.clone()))
            .collect();
        (!streams.is_empty()).then_some(streams)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::disc::disc;
    use crate::keep::Key;
    use crate::lookup::tmdb::TmdbKind;
    use crate::plan::fixtures::{pinned, CHERNOBYL_1, ENG_AC3, ENG_AC3_2CH, ENG_PGS, FIREFLY_1_API, FIREFLY_2, VIDEO};
    use crate::robot::parse;
    use crate::testsupport::scan_text;

    #[test]
    fn an_unknown_key_in_the_answers_is_refused_naming_it() {
        let refused = overrides_from_value(&serde_json::json!({"subtitle": []})).unwrap_err();
        let keys = "identity, season, titles, audio, subtitles, collision, folder, stays";
        assert_eq!(refused, format!("overrides: unknown key \"subtitle\" ({keys})"));
        assert_eq!(overrides_from_value(&serde_json::json!([1])).unwrap_err(), "overrides: not an object");
        assert_eq!(overrides_from_value(&serde_json::json!({})).unwrap(), Overrides::default());
        assert!(overrides_from_value(&serde_json::json!({"audio": [{"title": 0, "stream": 1, "action": "louder"}]}))
            .unwrap_err()
            .starts_with("overrides: "));
    }

    /// What stands is written under a key of its own, which is as strict, and only where the user said it.
    #[test]
    fn what_the_user_keeps_as_it_stands_reads_and_writes() {
        let given = serde_json::json!({"stays": {
            "audio": [{"title": 0, "stream": 1, "action": "keep", "order": 0, "default": true}],
            "subtitles": [{"title": 0, "stream": 9, "action": "commentary"}],
        }});
        let read = overrides_from_value(&given).unwrap();
        let first = AudioOverride::Keep { order: Some(0), default: true };
        assert_eq!(read.stays.audio, [AudioTrackOverride { title: 0, stream: 1, action: first }]);
        let commentary = SubtitleTrackOverride { title: 0, stream: 9, action: SubtitleOverride::Commentary };
        assert_eq!(read.stays.subtitles, [commentary]);
        assert!(!read.is_empty() && read.audio.is_empty() && read.subtitles.is_empty());
        assert_eq!(serde_json::to_value(&read).unwrap()["stays"], given["stays"]);
        let refused = overrides_from_value(&serde_json::json!({"stays": {"sound": []}})).unwrap_err();
        assert!(refused.starts_with("overrides: ") && refused.contains("sound"), "{refused}");
        // Neither is written where the user said nothing of the kind.
        let action = Collision::Replace;
        let collision = vec![CollisionAnswer { path: "made up".to_string(), action, file: None }];
        let written = serde_json::to_string(&Overrides { collision, ..Overrides::default() }).unwrap();
        assert!(!written.contains("stays") && !written.contains("file"), "{written}");
    }

    /// An answer to a track ends what the user said before of leaving it as it stood. What is said later is kept beside
    /// the answer.
    #[test]
    fn a_later_word_for_a_track_ends_what_it_was_to_stay_as() {
        let json = |value| overrides_from_value(&value).unwrap();
        let track = |stream: u32, action: &str| serde_json::json!({"title": 0, "stream": stream, "action": action});
        let kept = |stream: u32, first: bool| {
            serde_json::json!({"title": 0, "stream": stream, "action": "keep", "order": 0, "default": first})
        };
        let regular = |stream: u32| {
            serde_json::json!({"title": 0, "stream": stream, "action": "keep", "role": "regular"})
        };
        let stays = |audio, subtitles| json(serde_json::json!({"stays": {"audio": audio, "subtitles": subtitles}}));
        let says = |audio, subtitles| json(serde_json::json!({"audio": audio, "subtitles": subtitles}));
        let list = |entries: &[&serde_json::Value]| serde_json::json!(entries);
        let none = || list(&[]);

        // An answer to a track that was to stay.
        let earlier = stays(list(&[&kept(1, false), &kept(2, false)]), list(&[&regular(8), &regular(9)]));
        let later = says(list(&[&track(2, "drop")]), list(&[&track(9, "drop")]));
        let merged = earlier.merged(&later);
        assert_eq!(merged.stays, stays(list(&[&kept(1, false)]), list(&[&regular(8)])).stays);
        assert_eq!((&merged.audio, &merged.subtitles), (&later.audio, &later.subtitles));
        // A track that is to stay as the sheet has it, after an answer to it. That one can say more, such as the place.
        let earlier = says(list(&[&kept(1, true), &track(2, "drop")]), list(&[&track(9, "commentary")]));
        let later = stays(list(&[&kept(1, true), &kept(2, false)]), list(&[&regular(9)]));
        let merged = earlier.merged(&later);
        assert_eq!((merged.audio, merged.subtitles, merged.stays), (earlier.audio, earlier.subtitles, later.stays));
        // One track plays first, by the later word.
        let earlier = says(list(&[&kept(2, true)]), none());
        let merged = earlier.merged(&stays(list(&[&kept(1, true)]), none()));
        assert_eq!(merged.audio, says(list(&[&kept(2, false)]), none()).audio);
        let merged = stays(list(&[&kept(2, true)]), none()).merged(&stays(list(&[&kept(1, true)]), none()));
        assert_eq!(merged.stays, stays(list(&[&kept(1, true), &kept(2, false)]), none()).stays);
    }

    #[test]
    fn a_later_answer_replaces_the_earlier_one_for_the_same_track_and_keeps_the_rest() {
        let json = |value| overrides_from_value(&value).unwrap();
        let first = json(serde_json::json!({"subtitles": [
            {"title": 0, "stream": 9, "action": "keep", "role": "sdh"},
            {"title": 0, "stream": 33, "action": "drop"}]}));
        let later = json(serde_json::json!({"subtitles": [{"title": 0, "stream": 9, "action": "keep", "role": "regular"}],
            "collision": [{"path": "M:/Movies/F (2000)/F (2000) - 2160p.mkv", "action": "keep_both"}]}));
        let merged = first.merged(&later);
        assert_eq!(merged.subtitles_of(0).unwrap()[&9], SubtitleOverride::Keep { role: SubtitleRole::Regular });
        assert_eq!(merged.subtitles_of(0).unwrap()[&33], SubtitleOverride::Drop);
        assert_eq!(merged.collision_for("m:\\movies\\f (2000)\\f (2000) - 2160p.mkv"), Some(Collision::KeepBoth));
        assert!(Overrides::default().is_empty() && !merged.is_empty());
    }

    /// T34-R6 and T43-R16: an identity, a season or a title role makes the plan again; a track or collision answer
    /// does not.
    #[test]
    fn an_identity_or_a_title_role_changes_the_plan() {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
        let identity = Overrides { identity: Some(film), ..Overrides::default() };
        let ignored = TitleOverrideEntry { title: 0, role: TitleRole::Ignored };
        let titles = Overrides { titles: vec![ignored], ..Overrides::default() };
        let collision = CollisionAnswer { path: "made up".to_string(), action: Collision::KeepBoth, file: None };
        let collisions = Overrides { collision: vec![collision], ..Overrides::default() };
        assert!(identity.change_the_plan() && titles.change_the_plan());
        assert!(!collisions.change_the_plan() && !Overrides::default().change_the_plan());
    }

    #[test]
    fn a_season_answer_changes_the_plan() {
        assert!(Overrides { season: Some(3), ..Overrides::default() }.change_the_plan());
    }

    /// The answer that names the folder `name`.
    fn use_folder(name: &str) -> Overrides {
        Overrides { folder: Some(FolderAnswer::Use(name.to_string())), ..Overrides::default() }
    }

    #[test]
    fn a_folder_answer_reads_and_writes_both_forms() {
        let chosen = use_folder("Synthetic Movie (2001)");
        let new = Overrides { folder: Some(FolderAnswer::New), ..Overrides::default() };
        for (overrides, word) in
            [(&chosen, serde_json::json!({"use": "Synthetic Movie (2001)"})), (&new, serde_json::json!("new"))]
        {
            assert_eq!(&overrides_from_value(&serde_json::json!({"folder": word})).unwrap(), overrides);
            let written = serde_json::to_value(overrides).unwrap();
            assert_eq!(written["folder"], word);
            assert_eq!(&overrides_from_value(&written).unwrap(), overrides);
            // The answers stand in an event too, which is read by its tag.
            let event = crate::job::Event::ReviewApproved {
                overrides: overrides.clone(),
                approved_reasons: vec![crate::review::ReviewReason::FolderFound],
            };
            assert_eq!(serde_json::from_str::<crate::job::Event>(&json_of(&event)).unwrap(), event);
        }
        assert_eq!(overrides_from_value(&serde_json::json!({"folder": null})).unwrap(), Overrides::default());
        for word in [serde_json::json!("old"), serde_json::json!(2), serde_json::json!({"use": 2})] {
            let refused = overrides_from_value(&serde_json::json!({"folder": word})).unwrap_err();
            assert!(refused.starts_with("overrides: "), "{refused}");
        }
    }

    #[test]
    fn a_folder_answer_that_is_no_folders_name_is_refused() {
        let long = "F".repeat(crate::folders::FOLDER_MAX_BYTES + 1);
        for name in [
            "", ".", "..", ".lazymkv-partial", "a/b", "a\\b", "C:", "Synthetic Movie ", "Synthetic Movie.",
            long.as_str(),
        ] {
            let refused = overrides_from_value(&serde_json::json!({"folder": {"use": name}})).unwrap_err();
            assert_eq!(refused, format!("folder: \"{name}\" is not the name of a folder"));
        }
        let refused = overrides_from_value(&serde_json::json!({"folder": {"use": "Synthetic\tMovie"}})).unwrap_err();
        assert_eq!(refused, "folder: \"SyntheticMovie\" is not the name of a folder");
    }

    /// LF-R8 (Review Focus 4): a folder was picked for one film, so it goes when the film is corrected.
    #[test]
    fn a_new_identity_drops_the_earlier_folder_answer() {
        let film = |id| Some(TmdbIdentity { kind: TmdbKind::Movie, id });
        let earlier = |identity| Overrides { identity, ..use_folder("Synthetic Movie (2001)") };
        let later = |identity| Overrides { identity, ..Overrides::default() };
        let kept = earlier(None).folder;
        for (before, after, folder) in [
            (film(900001), film(900002), None),
            // Answers without an identity cannot tell which film the folder was picked for.
            (None, film(900002), None),
            (film(900001), Some(TmdbIdentity { kind: TmdbKind::Tv, id: 900001 }), None),
            (film(900001), film(900001), kept.clone()),
            (film(900001), None, kept.clone()),
            (None, None, kept.clone()),
        ] {
            assert_eq!(earlier(before).merged(&later(after)).folder, folder, "{before:?}, then {after:?}");
        }
        for brought in [FolderAnswer::New, FolderAnswer::Use("Another Synthetic Movie".to_string())] {
            for after in [film(900002), film(900001), None] {
                let given = Overrides { folder: Some(brought.clone()), ..later(after) };
                assert_eq!(earlier(film(900001)).merged(&given).folder, Some(brought.clone()));
            }
        }
        assert_eq!(later(film(900001)).merged(&Overrides::default()).folder, None);
    }

    /// The folder says where a film goes, nothing about the disc (LF-R12): it changes no plan and is no answer to
    /// remember for the disc.
    #[test]
    fn a_folder_alone_is_no_answer_about_the_disc() {
        for folder in [FolderAnswer::New, FolderAnswer::Use("Synthetic Movie (2001)".to_string())] {
            let alone = Overrides { folder: Some(folder), ..Overrides::default() };
            assert!(!alone.is_empty() && !alone.change_the_plan());
            assert!(alone.about_the_disc().is_empty());
            let season = Overrides { season: Some(3), ..Overrides::default() };
            assert_eq!(Overrides { season: Some(3), ..alone }.about_the_disc(), season);
        }
    }

    /// A `review.json` from before the folder answer has no such key, and one without a folder is written as before.
    #[test]
    fn answers_from_before_the_folder_still_load() {
        let old = r#"{"identity":null,"season":3,"titles":[],"audio":[],"subtitles":[],"collision":[]}"#;
        let read: Overrides = serde_json::from_str(old).unwrap();
        assert_eq!(read, Overrides { season: Some(3), ..Overrides::default() });
        assert_eq!(json_of(&read), old);
    }

    /// Ledger line 86: `merged` takes the later identity and season when it has them and keeps the earlier ones when it
    /// has none, replaces titles by title and audio by title and stream, keeps the rest, and sorts every list by its key.
    #[test]
    fn merged_takes_identity_titles_and_audio_from_the_later_round_and_sorts_them() {
        let json = |value| overrides_from_value(&value).unwrap();
        let first = json(serde_json::json!({
            "identity": {"kind": "movie", "id": 900001},
            "season": 2,
            "titles": [{"title": 3, "role": "ignored"}, {"title": 1, "role": "feature"}],
            "audio": [{"title": 1, "stream": 4, "action": "drop"}, {"title": 0, "stream": 2, "action": "commentary"}]}));
        let later = json(serde_json::json!({
            "titles": [{"title": 1, "role": "ignored"}, {"title": 2, "role": "feature"}],
            "audio": [{"title": 1, "stream": 4, "action": "keep", "order": 0, "default": false},
                      {"title": 0, "stream": 1, "action": "drop"}]}));
        let merged = first.merged(&later);
        assert_eq!(merged.identity, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 }));
        assert_eq!(merged.season, Some(2));
        let titles: Vec<(u32, TitleRole)> = merged.titles.iter().map(|entry| (entry.title, entry.role.clone())).collect();
        assert_eq!(titles, vec![(1, TitleRole::Ignored), (2, TitleRole::Feature), (3, TitleRole::Ignored)]);
        let audio: Vec<(u32, u32, AudioOverride)> =
            merged.audio.iter().map(|entry| (entry.title, entry.stream, entry.action.clone())).collect();
        let expected = vec![
            (0, 1, AudioOverride::Drop),
            (0, 2, AudioOverride::Commentary),
            (1, 4, AudioOverride::Keep { order: Some(0), default: false }),
        ];
        assert_eq!(audio, expected);
        let identity = json(serde_json::json!({"identity": {"kind": "tv", "id": 1437}, "season": 1}));
        let replaced = merged.merged(&identity);
        assert_eq!((replaced.identity, replaced.season), (Some(TmdbIdentity { kind: TmdbKind::Tv, id: 1437 }), Some(1)));
    }

    /// Final review (K-I1): a later round's `default` answer for a title takes the default from every earlier answer of
    /// that title, which stays kept at its order; another title's default is left.
    #[test]
    fn a_later_default_answer_clears_the_earlier_defaults_of_its_title() {
        let json = |value| overrides_from_value(&value).unwrap();
        let first = json(serde_json::json!({"audio": [
            {"title": 0, "stream": 2, "action": "keep", "order": 0, "default": true},
            {"title": 1, "stream": 2, "action": "keep", "order": 0, "default": true}]}));
        let later = json(serde_json::json!({"audio": [{"title": 0, "stream": 3, "action": "keep", "order": 1, "default": true}]}));
        let merged = first.merged(&later);
        assert_eq!(merged.audio_of(0).unwrap()[&2], AudioOverride::Keep { order: Some(0), default: false });
        assert_eq!(merged.audio_of(0).unwrap()[&3], AudioOverride::Keep { order: Some(1), default: true });
        assert_eq!(merged.audio_of(1).unwrap()[&2], AudioOverride::Keep { order: Some(0), default: true });
    }

    fn json_of<T: serde::Serialize>(value: &T) -> String {
        serde_json::to_string(value).unwrap()
    }

    /// Writes `value` as JSON and reads it back: the same value.
    fn round_trips<T>(value: &T)
    where
        T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(&serde_json::from_str::<T>(&json_of(value)).unwrap(), value);
    }

    /// The signature of an English stereo Dolby Digital stream at `position` among identical ones.
    fn eng_ac3_2(position: u32) -> StreamSignature {
        StreamSignature { kind: StreamKind::Audio, language: Some("eng".to_string()), codec: Family::Ac3, channels: Some(2), position }
    }

    /// The signature of an English PGS subtitle stream at `position` among identical ones.
    fn eng_pgs(position: u32) -> StreamSignature {
        StreamSignature { kind: StreamKind::Subtitles, language: Some("eng".to_string()), codec: Family::Pgs, channels: None, position }
    }

    fn remembered_title(
        source_file: Option<&str>,
        dvd_title: Option<&str>,
        segment_map: &str,
        seconds: u32,
        role: TitleRole,
    ) -> RememberedTitle {
        RememberedTitle {
            source_file: source_file.map(str::to_string),
            dvd_title: dvd_title.map(str::to_string),
            segment_map: segment_map.to_string(),
            seconds,
            role,
            streams: None,
            audio: Vec::new(),
            subtitles: Vec::new(),
        }
    }

    fn episodes(season: u32, numbers: &[u32]) -> TitleRole {
        TitleRole::Episodes { season, episodes: numbers.to_vec() }
    }

    /// What Remember (spec 11) stores for Firefly's first DVD (TMDb show 1437): its three episode titles by attribute 24,
    /// each with its track overrides by signature (the pilot's second stereo track marked commentary, the next
    /// episode's kept), and its two short titles ignored.
    fn firefly_remembered() -> Remembered {
        let vobsub =
            StreamSignature { kind: StreamKind::Subtitles, language: Some("eng".to_string()), codec: Family::VobSub, channels: None, position: 0 };
        let regular = SubtitleOverrideEntry {
            signature: vobsub,
            action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
            by: None,
        };
        let mut pilot = remembered_title(None, Some("01"), "1-2,3,4-6,7-10,11-15,16-20,21-24,25", 5186, episodes(1, &[1]));
        pilot.audio = vec![
            AudioOverrideEntry {
                signature: eng_ac3_2(0),
                action: AudioOverride::Keep { order: Some(0), default: true },
                by: None,
            },
            AudioOverrideEntry { signature: eng_ac3_2(1), action: AudioOverride::Commentary, by: None },
        ];
        pilot.subtitles = vec![regular.clone()];
        let mut second = remembered_title(None, Some("02"), "1,2-6,7-11,12-14,15", 2554, episodes(1, &[2]));
        second.audio = vec![
            AudioOverrideEntry {
                signature: eng_ac3_2(0),
                action: AudioOverride::Keep { order: Some(0), default: true },
                by: None,
            },
            AudioOverrideEntry {
                signature: eng_ac3_2(1),
                action: AudioOverride::Keep { order: Some(1), default: false },
                by: None,
            },
        ];
        second.subtitles = vec![regular];
        Remembered {
            fingerprint: FIREFLY_1_API.to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Tv, id: 1437 },
            titles: vec![
                pilot,
                second,
                remembered_title(None, Some("03"), "1-4,5-10,11-14,15", 2627, episodes(1, &[3])),
                remembered_title(None, Some("05"), "1,2", 7, TitleRole::Ignored),
                remembered_title(None, Some("06"), "1,2", 11, TitleRole::Ignored),
            ],
            by: None,
            keep: None,
        }
    }

    #[test]
    fn title_roles_are_written_with_the_spec_spellings() {
        let roles = [
            (TitleRole::Feature, r#"{"role":"feature"}"#),
            (TitleRole::Cut { edition: "Unrated Cut".to_string() }, r#"{"role":"cut","edition":"Unrated Cut"}"#),
            (episodes(3, &[12, 13]), r#"{"role":"episodes","season":3,"episodes":[12,13]}"#),
            (TitleRole::Ignored, r#"{"role":"ignored"}"#),
        ];
        for (role, text) in roles {
            assert_eq!(json_of(&role), text);
            round_trips(&role);
        }
    }

    #[test]
    fn a_stream_signature_is_written_kind_language_codec_channels_position() {
        assert_eq!(
            json_of(&eng_ac3_2(1)),
            format!(
                r#"{{"kind":{},"language":"eng","codec":{},"channels":2,"position":1}}"#,
                json_of(&StreamKind::Audio),
                json_of(&Family::Ac3)
            )
        );
        let video = StreamSignature { kind: StreamKind::Video, language: None, codec: Family::Hevc, channels: None, position: 0 };
        assert_eq!(
            json_of(&video),
            format!(
                r#"{{"kind":{},"language":null,"codec":{},"channels":null,"position":0}}"#,
                json_of(&StreamKind::Video),
                json_of(&Family::Hevc)
            )
        );
        round_trips(&video);
    }

    #[test]
    fn override_entries_write_the_action_beside_the_signature() {
        let audio = json_of(&eng_ac3_2(0));
        let cases = [
            (
                AudioOverride::Keep { order: Some(1), default: true },
                format!(r#"{{"signature":{audio},"action":"keep","order":1,"default":true}}"#),
            ),
            (AudioOverride::Drop, format!(r#"{{"signature":{audio},"action":"drop"}}"#)),
            (AudioOverride::Commentary, format!(r#"{{"signature":{audio},"action":"commentary"}}"#)),
        ];
        for (action, text) in cases {
            let entry = AudioOverrideEntry { signature: eng_ac3_2(0), action, by: None };
            assert_eq!(json_of(&entry), text);
            round_trips(&entry);
        }
        let subtitles = json_of(&eng_pgs(0));
        let sdh = SubtitleOverrideEntry {
            signature: eng_pgs(0),
            action: SubtitleOverride::Keep { role: SubtitleRole::Sdh },
            by: None,
        };
        assert_eq!(
            json_of(&sdh),
            format!(r#"{{"signature":{subtitles},"action":"keep","role":{}}}"#, json_of(&SubtitleRole::Sdh))
        );
        round_trips(&sdh);
        for (action, word) in [(SubtitleOverride::Drop, "drop"), (SubtitleOverride::Commentary, "commentary")] {
            let entry = SubtitleOverrideEntry { signature: eng_pgs(0), action, by: None };
            assert_eq!(json_of(&entry), format!(r#"{{"signature":{subtitles},"action":"{word}"}}"#));
            round_trips(&entry);
        }
    }

    #[test]
    fn collision_actions_use_the_spec_spellings() {
        assert_eq!(Collision::ALL.map(Collision::as_str), ["keep_both", "replace", "discard"]);
        for collision in Collision::ALL {
            assert_eq!(json_of(&collision), format!("\"{}\"", collision.as_str()));
            assert_eq!(collision.as_str().parse::<Collision>(), Ok(collision));
            round_trips(&collision);
        }
        assert_eq!(
            "keep-both".parse::<Collision>(),
            Err("'keep-both' is not a collision action (keep_both, replace or discard)".to_string())
        );
    }

    #[test]
    fn a_remembered_file_round_trips_through_json() {
        let remembered = firefly_remembered();
        let text = serde_json::to_string_pretty(&remembered).unwrap();
        assert_eq!(serde_json::from_str::<Remembered>(&text).unwrap(), remembered);
    }

    #[test]
    fn a_remembered_file_is_written_with_its_fields_in_order() {
        let remembered = Remembered {
            fingerprint: FIREFLY_1_API.to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Tv, id: 1437 },
            titles: vec![remembered_title(None, Some("05"), "1,2", 7, TitleRole::Ignored)],
            by: None,
            keep: None,
        };
        assert_eq!(
            json_of(&remembered),
            format!(
                concat!(
                    r#"{{"fingerprint":"5A961BC67EB34171F24852D3A7688020","tmdb":{},"titles":[{{"source_file":null,"#,
                    r#""dvd_title":"05","segment_map":"1,2","seconds":7,"role":{{"role":"ignored"}},"audio":[],"#,
                    r#""subtitles":[]}}]}}"#
                ),
                json_of(&remembered.tmdb)
            )
        );
    }

    /// A "keep" without its place, which only `Remembered::under` makes, is refused in a file as before.
    #[test]
    fn a_keep_without_its_place_is_refused() {
        for order in ["", r#""order":null,"#] {
            let text = format!(r#"{{"title":0,"stream":1,"action":"keep",{order}"default":true}}"#);
            assert!(serde_json::from_str::<AudioTrackOverride>(&text).is_err(), "{text}");
        }
    }

    /// KP3-R11: under other answers only what the rules from before the choices cannot have written is the user's. A
    /// Spanish movie; the answers are its own language and German. The word "default" is the user's behind the first
    /// place alone (KP3-E15).
    #[test]
    fn a_file_without_marks_is_the_user_s_only_where_the_old_rules_differ() {
        use crate::keep::{todays_answers, Language, SoundLanguages};
        use crate::lang::wanted_languages;
        let keep = |order, default| AudioOverride::Keep { order, default };
        let (first, later, chosen) = (keep(Some(0), true), keep(Some(1), false), keep(Some(1), true));
        let (kept, played_first) = (keep(None, false), keep(None, true));
        let (drop, commentary) = (AudioOverride::Drop, AudioOverride::Commentary);
        // Each sound track with its flags and the file's word for it, and what is left when that is the user's: a
        // "keep" without the place, and with the default only where the rules do not write one (KP3-R14, KP3-E15).
        let sound = [
            ("spa", "6", "0", &first, None),
            ("eng", "6", "0", &later, None),
            ("eng", "2", "0", &commentary, Some(&commentary)),
            ("eng", "2", "1", &later, Some(&kept)),
            // A copy: the scan says that MakeMKV made it from another track.
            ("eng", "6", "2048", &later, Some(&kept)),
            ("fra", "6", "0", &first, Some(&kept)),
            ("fra", "2", "0", &chosen, Some(&played_first)),
            ("eng", "6", "0", &chosen, Some(&played_first)),
            ("deu", "6", "0", &drop, None),
            ("eng", "2", "2", &drop, None),
            ("eng", "2", "0", &drop, None),
        ];
        let keep_regular = SubtitleOverride::Keep { role: SubtitleRole::Regular };
        // The same for subtitles, on a Blu-ray and on a DVD, whose mark for the makers' comments counts: whether the
        // file's word is the user's.
        let of_blu_ray = [
            ("deu", "0", SubtitleOverride::Drop, false),
            ("eng", "0", SubtitleOverride::Drop, false),
            ("eng", "0", SubtitleOverride::Commentary, true),
            ("eng", "1", keep_regular.clone(), false),
        ];
        let of_dvd = [("eng", "0", keep_regular.clone(), false), ("eng", "1", keep_regular, true)];
        for (dvd, subtitles) in [(false, &of_blu_ray[..]), (true, &of_dvd[..])] {
            let mut streams: Vec<Vec<(u32, &str)>> = vec![VIDEO.to_vec()];
            for (language, channels, flags, _, _) in sound {
                let attrs = [(1, "Audio"), (3, language), (5, "A_AC3"), (6, "DD"), (14, channels), (22, flags)];
                streams.push(attrs.to_vec());
            }
            for (language, flags, _, _) in subtitles {
                let codec = if dvd { "S_VOBSUB" } else { "S_HDMV/PGS" };
                streams.push(vec![(1, "Subtitles"), (3, *language), (5, codec), (22, *flags)]);
            }
            let streams: Vec<(u32, &[(u32, &str)])> = (0..).zip(streams.iter().map(Vec::as_slice)).collect();
            let source = if dvd { (24, "01") } else { (16, "00800.mpls") };
            let text = scan_text(&[(1, "A disc")], &[(0, &[(9, "2:00:00"), source, (26, "1")], &streams)]);
            let disc = disc(&parse(&text)).unwrap();
            let listed = &disc.title(0).unwrap().streams;

            let (source_file, dvd_title) = if dvd { (None, Some("01")) } else { (Some("00800.mpls"), None) };
            let mut title = remembered_title(source_file, dvd_title, "1", 7200, TitleRole::Feature);
            title.streams = Some(stream_list(listed));
            for (at, (_, _, _, action, _)) in sound.iter().enumerate() {
                let signature = signature(listed, at + 1);
                title.audio.push(AudioOverrideEntry { signature, action: (*action).clone(), by: None });
            }
            for (at, (_, _, action, _)) in subtitles.iter().enumerate() {
                let signature = signature(listed, at + 1 + sound.len());
                title.subtitles.push(SubtitleOverrideEntry { signature, action: action.clone(), by: None });
            }
            let file = remembered_with(vec![title]);

            let work = wanted_languages(Some("es"));
            let own_and_german = SoundLanguages::List(vec![Language::Own, Language::Code("deu".to_string())]);
            let changed = Keep { sound_languages: Some(own_and_german), ..todays_answers() }.answers().unwrap();
            let left = file.under(&changed, &disc, &work);
            let by = Some(By::User);
            let expected: Vec<AudioOverrideEntry> = (1..)
                .zip(sound)
                .filter_map(|(at, (_, _, _, _, users))| {
                    Some(AudioOverrideEntry { signature: signature(listed, at), action: users?.clone(), by })
                })
                .collect();
            assert_eq!(left.titles[0].audio, expected, "dvd: {dvd}");
            let expected: Vec<SubtitleOverrideEntry> = (1 + sound.len()..)
                .zip(subtitles)
                .filter(|(_, (_, _, _, users))| *users)
                .map(|(at, (_, _, action, _))| SubtitleOverrideEntry {
                    signature: signature(listed, at),
                    action: action.clone(),
                    by,
                })
                .collect();
            assert_eq!(left.titles[0].subtitles, expected, "dvd: {dvd}");

            // Under today's rules, given as answers or as the rules from before the choices, the file is whole.
            for now in [todays_answers().answers().unwrap(), Answers::before_choices(&Settings::default())] {
                assert!(matches!(file.under(&now, &disc, &work), Cow::Borrowed(whole) if *whole == file));
            }
        }
    }

    /// Whether a job under the answers of `now` reads a file made under `then` whole.
    fn read_whole(then: &Keep, now: &Keep) -> bool {
        let scanned = blu_ray(&[(0, &[(9, "1:40:00"), (16, "00800.mpls"), (26, "1,2,3")])]);
        let file = Remembered { keep: Some(then.clone()), ..remembered_with(Vec::new()) };
        let read = file.under(&now.answers().unwrap(), &scanned, &crate::lang::wanted_languages(Some("en")));
        matches!(read, Cow::Borrowed(_))
    }

    #[test]
    fn a_file_whose_group_has_an_open_question_is_whole_for_no_answers() {
        let today = crate::keep::todays_answers();
        let open = Keep { commentaries: None, ..today.clone() };
        assert!(open.answers().is_err());
        assert!(read_whole(&today, &today));
        assert!(!read_whole(&open, &today));
    }

    /// KP6-E9: a file never holds an extra, so an answer about them makes no file another answer's.
    #[test]
    fn an_answer_about_extras_leaves_a_file_whole() {
        let with = |changes: &[(Key, &str)]| {
            let mut keep = crate::keep::todays_answers();
            for (key, value) in changes {
                keep.set(*key, Some(value)).unwrap();
            }
            keep
        };
        let (left_out, kept) = (with(&[(Key::Extras, "leave_out")]), with(&[(Key::Extras, "keep")]));
        assert_ne!(left_out.answers().unwrap(), kept.answers().unwrap());
        assert!(read_whole(&left_out, &kept) && read_whole(&kept, &left_out));
        // Any other changed answer counts, also beside this one.
        for key in [Key::Commentaries, Key::SimplerCopy] {
            let changed = |extras: &str| {
                let now = match crate::keep::todays_answers().answers().unwrap().keeps(key) {
                    Some(true) => "leave_out",
                    _ => "keep",
                };
                with(&[(Key::Extras, extras), (key, now)])
            };
            assert!(!read_whole(&left_out, &changed("keep")), "{key:?}");
            assert!(!read_whole(&left_out, &changed("leave_out")), "{key:?}");
        }
    }

    /// An answer that `scope: everything` hides holds nothing, so a change of it changes nothing.
    #[test]
    fn a_hidden_answer_leaves_a_file_whole() {
        let with = |changes: &[(Key, &str)]| {
            let mut keep = crate::keep::todays_answers();
            for (key, value) in changes {
                keep.set(*key, Some(value)).unwrap();
            }
            keep
        };
        let everything = with(&[(Key::Scope, "everything")]);
        let hidden = with(&[(Key::Scope, "everything"), (Key::Commentaries, "keep"), (Key::SoundTracks, "first")]);
        assert_ne!(everything, hidden);
        assert!(read_whole(&everything, &hidden));
        // The question for the first track is shown all the same.
        assert!(!read_whole(&everything, &with(&[(Key::Scope, "everything"), (Key::FirstTrack, "quality")])));
    }

    /// KP3-E31: the rules put the first language before the others of its list (`keep::Languages`), so the place where
    /// it was typed changes nothing. The order of the others does, and so does the whole order where no subtitles come
    /// first.
    #[test]
    fn the_place_of_the_first_language_in_its_list_leaves_a_file_whole() {
        let with = |changes: &[(Key, &str)]| {
            let mut keep = crate::keep::todays_answers();
            for (key, value) in changes {
                keep.set(*key, Some(value)).unwrap();
            }
            keep
        };
        let both_ways = |one: &[(Key, &str)], other: &[(Key, &str)]| {
            let (one, other) = (with(one), with(other));
            let whole = read_whole(&one, &other);
            assert_eq!(read_whole(&other, &one), whole);
            whole
        };
        let sound = |list| [(Key::SoundLanguages, list)];
        assert!(both_ways(&sound("eng,own"), &[]));
        assert!(both_ways(&sound("deu,own,eng"), &sound("own,deu,eng")));
        assert!(!both_ways(&sound("own,eng,deu"), &sound("own,deu,eng")));
        assert!(!both_ways(&sound("eng,own"), &[(Key::SoundLanguages, "own,eng"), (Key::FirstLanguage, "eng")]));

        let subtitles = |list, first| [(Key::SubtitleLanguages, list), (Key::FirstSubtitles, first)];
        assert!(both_ways(&subtitles("deu,eng", "eng"), &subtitles("eng,deu", "eng")));
        assert!(!both_ways(&subtitles("eng,deu,fra", "eng"), &subtitles("eng,fra,deu", "eng")));
        assert!(!both_ways(&subtitles("deu,eng", "none"), &subtitles("eng,deu", "none")));

        // A file from before the answers, and what the user typed stays as it is.
        let typed = with(&sound("eng,own")).answers().unwrap();
        let scanned = blu_ray(&[(0, &[(9, "1:40:00"), (16, "00800.mpls"), (26, "1,2,3")])]);
        let file = remembered_with(Vec::new());
        assert_eq!(file.keep, None);
        let read = file.under(&typed, &scanned, &crate::lang::wanted_languages(Some("en")));
        assert!(matches!(read, Cow::Borrowed(_)));
        let said = &crate::keep::say_back(&typed, 7)[0];
        assert!(said.starts_with("You get the sound in English and in the movie's own language, "), "{said}");
    }

    #[test]
    fn empty_overrides_are_written_with_every_key() {
        assert_eq!(
            json_of(&Overrides::default()),
            r#"{"identity":null,"season":null,"titles":[],"audio":[],"subtitles":[],"collision":[]}"#
        );
    }

    #[test]
    fn overrides_round_trip_through_json_as_sorted_entries_and_answer_their_lookups() {
        let identity = TmdbIdentity { kind: TmdbKind::Tv, id: 2316 };
        let keep = AudioOverride::Keep { order: Some(0), default: true };
        let forced = SubtitleOverride::Keep { role: SubtitleRole::Forced };
        let overrides = Overrides {
            identity: Some(identity),
            season: Some(3),
            titles: vec![
                TitleOverrideEntry { title: 3, role: episodes(3, &[12, 13]) },
                TitleOverrideEntry { title: 4, role: TitleRole::Ignored },
            ],
            audio: vec![
                AudioTrackOverride { title: 0, stream: 1, action: keep.clone() },
                AudioTrackOverride { title: 0, stream: 3, action: AudioOverride::Commentary },
            ],
            subtitles: vec![
                SubtitleTrackOverride { title: 0, stream: 5, action: forced.clone() },
                SubtitleTrackOverride { title: 0, stream: 6, action: SubtitleOverride::Drop },
            ],
            collision: vec![CollisionAnswer {
                path: r"\\nas\media\Movies\Film\Film.mkv".to_string(),
                action: Collision::KeepBoth,
                file: None,
            }],
            folder: None,
            stays: Stays::default(),
        };
        let text = json_of(&overrides);
        assert_eq!(
            text,
            format!(
                concat!(
                    r#"{{"identity":{},"season":3,"titles":[{{"title":3,"role":"episodes","season":3,"episodes":[12,13]}},"#,
                    r#"{{"title":4,"role":"ignored"}}],"audio":[{{"title":0,"stream":1,"action":"keep","order":0,"#,
                    r#""default":true}},{{"title":0,"stream":3,"action":"commentary"}}],"subtitles":[{{"title":0,"#,
                    r#""stream":5,"action":"keep","role":{}}},{{"title":0,"stream":6,"action":"drop"}}],"#,
                    r#""collision":[{{"path":"\\\\nas\\media\\Movies\\Film\\Film.mkv","action":"keep_both"}}]}}"#
                ),
                json_of(&identity),
                json_of(&SubtitleRole::Forced)
            )
        );
        assert_eq!(serde_json::from_str::<Overrides>(&text).unwrap(), overrides);

        assert_eq!(overrides.title_role(3), Some(&episodes(3, &[12, 13])));
        assert_eq!(overrides.title_role(4), Some(&TitleRole::Ignored));
        assert_eq!(overrides.title_role(0), None);
        assert_eq!(overrides.audio_of(0), Some(BTreeMap::from([(1, keep), (3, AudioOverride::Commentary)])));
        assert_eq!(overrides.audio_of(3), None);
        assert_eq!(overrides.subtitles_of(0), Some(BTreeMap::from([(5, forced), (6, SubtitleOverride::Drop)])));
        assert_eq!(overrides.subtitles_of(1), None);
        // Resolve collision answers its own path only, whatever its case or separators; nothing here discards the job.
        assert_eq!(overrides.collision_for(r"\\nas\media\Movies\Film\Film.mkv"), Some(Collision::KeepBoth));
        assert_eq!(overrides.collision_for("//NAS/media/movies/film/film.mkv"), Some(Collision::KeepBoth));
        assert_eq!(overrides.collision_for(r"\\nas\media\Movies\Other\Other.mkv"), None);
        assert!(!overrides.discards());
        let discarded = Overrides {
            collision: vec![CollisionAnswer {
                path: "/srv/Film.mkv".to_string(),
                action: Collision::Discard,
                file: None,
            }],
            ..Overrides::default()
        };
        assert!(discarded.discards());
    }

    // VIDEO, ENG_AC3 (six channels), ENG_AC3_2CH and ENG_PGS are the `plan::fixtures` streams (AVC video; English PGS subtitles).
    const SPA_AC3_2CH: &[(u32, &str)] = &[(1, "Audio"), (3, "spa"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];
    const ENG_DTS_HD_MA_6CH: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_DTS"), (6, "DTS-HD MA"), (7, "DTS-HD Master Audio"), (14, "6")];
    const SPA_PGS: &[(u32, &str)] = &[(1, "Subtitles"), (3, "spa"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];

    /// Title 0 of a synthetic Blu-ray scan whose stream n has the attributes `streams[n]`.
    fn title_with(streams: &[&[(u32, &str)]]) -> Title {
        let numbered: Vec<(u32, &[(u32, &str)])> =
            streams.iter().enumerate().map(|(number, attrs)| (number as u32, *attrs)).collect();
        let attrs: &[(u32, &str)] = &[(9, "1:00:00"), (16, "00800.mpls"), (26, "1")];
        let text = scan_text(&[(1, "Blu-ray disc")], &[(0, attrs, numbered.as_slice())]);
        let mut typed = disc(&parse(&text)).unwrap();
        typed.titles.remove(&0).unwrap()
    }

    #[test]
    fn a_stream_signature_counts_its_position_among_identical_streams() {
        let title =
            title_with(&[VIDEO, ENG_AC3_2CH, ENG_DTS_HD_MA_6CH, ENG_AC3_2CH, SPA_AC3_2CH, ENG_PGS, ENG_PGS, ENG_AC3]);
        let streams = &title.streams;
        assert_eq!(
            signature(streams, 0),
            StreamSignature { kind: StreamKind::Video, language: None, codec: Family::Avc, channels: None, position: 0 }
        );
        assert_eq!(signature(streams, 1), eng_ac3_2(0));
        assert_eq!(
            signature(streams, 2),
            StreamSignature { kind: StreamKind::Audio, language: Some("eng".to_string()), codec: Family::DtsHdMa, channels: Some(6), position: 0 }
        );
        assert_eq!(signature(streams, 3), eng_ac3_2(1));
        assert_eq!(
            signature(streams, 4),
            StreamSignature { kind: StreamKind::Audio, language: Some("spa".to_string()), codec: Family::Ac3, channels: Some(2), position: 0 }
        );
        assert_eq!(signature(streams, 5), eng_pgs(0));
        assert_eq!(signature(streams, 6), eng_pgs(1));
        // Six channels make it a different stream from the stereo ones, though language and codec agree.
        assert_eq!(
            signature(streams, 7),
            StreamSignature { kind: StreamKind::Audio, language: Some("eng".to_string()), codec: Family::Ac3, channels: Some(6), position: 0 }
        );
    }

    #[test]
    fn audio_overrides_follow_the_stream_signature_not_the_stream_number() {
        let dts = StreamSignature { kind: StreamKind::Audio, language: Some("eng".to_string()), codec: Family::DtsHdMa, channels: Some(6), position: 0 };
        let spanish = StreamSignature { kind: StreamKind::Audio, language: Some("spa".to_string()), codec: Family::Ac3, channels: Some(2), position: 0 };
        // Remembered from a scan listing video, English stereo, English DTS-HD MA, English stereo and Spanish stereo.
        let overrides = vec![
            AudioOverrideEntry {
                signature: dts,
                action: AudioOverride::Keep { order: Some(0), default: true },
                by: None,
            },
            AudioOverrideEntry { signature: eng_ac3_2(1), action: AudioOverride::Commentary, by: None },
            AudioOverrideEntry { signature: spanish, action: AudioOverride::Drop, by: None },
            // No stream of the title has this signature.
            AudioOverrideEntry { signature: eng_ac3_2(2), action: AudioOverride::Drop, by: None },
            // A subtitle signature in an audio entry never lands on the subtitle stream.
            AudioOverrideEntry { signature: eng_pgs(0), action: AudioOverride::Drop, by: None },
        ];
        // This scan lists the same streams in another order.
        let title = title_with(&[VIDEO, ENG_DTS_HD_MA_6CH, ENG_AC3_2CH, SPA_AC3_2CH, ENG_AC3_2CH, ENG_PGS]);
        assert_eq!(
            apply_audio(&overrides, &title.streams),
            BTreeMap::from([(1, &overrides[0].action), (3, &overrides[2].action), (4, &overrides[1].action)])
        );
        assert_eq!(apply_audio(&[], &title.streams), BTreeMap::new());
    }

    #[test]
    fn subtitle_overrides_follow_the_stream_signature_and_ignore_other_kinds() {
        let overrides = vec![
            SubtitleOverrideEntry {
                signature: eng_pgs(0),
                action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
                by: None,
            },
            SubtitleOverrideEntry {
                signature: eng_pgs(1),
                action: SubtitleOverride::Keep { role: SubtitleRole::Sdh },
                by: None,
            },
            SubtitleOverrideEntry { signature: eng_pgs(2), action: SubtitleOverride::Drop, by: None },
            // An audio signature in a subtitle entry never lands on the audio stream.
            SubtitleOverrideEntry {
                signature: eng_ac3_2(0),
                action: SubtitleOverride::Keep { role: SubtitleRole::Forced },
                by: None,
            },
        ];
        let title = title_with(&[VIDEO, ENG_AC3_2CH, ENG_PGS, SPA_PGS, ENG_PGS, ENG_PGS]);
        assert_eq!(
            apply_subtitles(&overrides, &title.streams),
            BTreeMap::from([(2, &overrides[0].action), (4, &overrides[1].action), (5, &overrides[2].action)])
        );
    }

    // The pinned logs CHERNOBYL_1 and FIREFLY_2 are read with Task 5's `plan::fixtures::pinned`.

    /// A synthetic Blu-ray scan: each title given by its attributes, with one English stereo audio stream.
    fn blu_ray(titles: &[(u32, &[(u32, &str)])]) -> Disc {
        let streams: &[(u32, &[(u32, &str)])] = &[(0, ENG_AC3_2CH)];
        let rows: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            titles.iter().map(|&(number, attrs)| (number, attrs, streams)).collect();
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &rows))).unwrap()
    }

    fn remembered_with(titles: Vec<RememberedTitle>) -> Remembered {
        Remembered {
            fingerprint: FIREFLY_1_API.to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Tv, id: 1437 },
            titles,
            by: None,
            keep: None,
        }
    }

    #[test]
    fn a_remembered_title_matches_by_source_file_segment_map_and_duration_within_2_s() {
        let two_longer: &[(u32, &str)] = &[(9, "0:58:56"), (16, "00801.mpls"), (26, "20")];
        let three_longer: &[(u32, &str)] = &[(9, "0:58:57"), (16, "00801.mpls"), (26, "20")];
        let other_playlist: &[(u32, &str)] = &[(9, "0:58:54"), (16, "00802.mpls"), (26, "20")];
        let other_map: &[(u32, &str)] = &[(9, "0:58:54"), (16, "00801.mpls"), (26, "21")];
        let two_shorter: &[(u32, &str)] = &[(9, "0:58:52"), (16, "00801.mpls"), (26, "20")];
        let scanned = blu_ray(&[(0, two_longer), (1, three_longer), (2, other_playlist), (3, other_map), (4, two_shorter)]);
        let remembered = remembered_title(Some("00801.mpls"), None, "20", 3534, episodes(1, &[1]));
        let matched: Vec<u32> =
            scanned.titles.values().filter(|title| match_title(&remembered, title)).map(|title| title.number).collect();
        assert_eq!(matched, vec![0, 4]);
    }

    #[test]
    fn a_remembered_title_never_matches_another_playlist_with_the_same_map_and_duration() {
        // Chernobyl disc 1 lists episode 1 twice: playlist 00801.mpls (title 1) and its clip 00020.m2ts (title 13), with
        // the same segment map and duration.
        let scanned = pinned(CHERNOBYL_1);
        let (playlist, clip) = (scanned.title(1).unwrap(), scanned.title(13).unwrap());
        assert_eq!((playlist.segment_map.as_str(), playlist.seconds), ("20", Some(3534)));
        assert_eq!((clip.segment_map.as_str(), clip.seconds), ("20", Some(3534)));
        let episode = remembered_title(Some("00801.mpls"), None, "20", 3534, episodes(1, &[1]));
        assert!(match_title(&episode, playlist));
        assert!(!match_title(&episode, clip));
        let remembered =
            remembered_with(vec![episode, remembered_title(Some("00020.m2ts"), None, "20", 3534, TitleRole::Ignored)]);
        assert_eq!(
            apply_titles(&remembered, &scanned),
            BTreeMap::from([(1, &remembered.titles[0].role), (13, &remembered.titles[1].role)])
        );
    }

    #[test]
    fn on_a_dvd_a_remembered_title_matches_by_dvd_title_number_not_segment_map() {
        // Firefly disc 2's titles 0 and 2 share the segment map 1-5,6-9,10-14,15 and last 0:43:51 and 0:43:49, within
        // 2 s of each other: only attribute 24 ("01", "03") tells them apart.
        let scanned = pinned(FIREFLY_2);
        let (shindig, reynolds) = (scanned.title(0).unwrap(), scanned.title(2).unwrap());
        assert_eq!(shindig.segment_map, reynolds.segment_map);
        assert_eq!((shindig.seconds, reynolds.seconds), (Some(2631), Some(2629)));
        let remembered = remembered_title(None, Some("03"), "1-5,6-9,10-14,15", 2629, episodes(1, &[6]));
        assert!(match_title(&remembered, reynolds));
        assert!(!match_title(&remembered, shindig));
        // Attribute 24 compares as a number: "3" is title "03".
        let as_number = remembered_title(None, Some("3"), "1-5,6-9,10-14,15", 2629, episodes(1, &[6]));
        assert!(match_title(&as_number, reynolds));
    }

    #[test]
    fn a_truncated_segment_map_matches_its_untruncated_prefix() {
        let full: &[(u32, &str)] = &[(9, "1:30:00"), (16, "00800.mpls"), (26, "101,102,103,104,105")];
        let other: &[(u32, &str)] = &[(9, "1:30:00"), (16, "00800.mpls"), (26, "101,102,104,105,106")];
        let truncated: &[(u32, &str)] = &[(9, "1:30:00"), (16, "00800.mpls"), (26, "101,102,103,10...")];
        let scanned = blu_ray(&[(0, full), (1, other), (2, truncated)]);
        let remembered_truncated = remembered_title(Some("00800.mpls"), None, "101,102,103,10...", 5400, TitleRole::Feature);
        assert!(match_title(&remembered_truncated, scanned.title(0).unwrap()));
        assert!(!match_title(&remembered_truncated, scanned.title(1).unwrap()));
        let remembered_full = remembered_title(Some("00800.mpls"), None, "101,102,103,104,105", 5400, TitleRole::Feature);
        assert!(match_title(&remembered_full, scanned.title(2).unwrap()));
    }

    #[test]
    fn a_title_without_a_duration_or_a_remembered_title_without_a_source_never_matches() {
        let no_duration: &[(u32, &str)] = &[(16, "00800.mpls"), (26, "1,2,3")];
        let timed: &[(u32, &str)] = &[(9, "1:00:00"), (16, "00800.mpls"), (26, "1,2,3")];
        let scanned = blu_ray(&[(0, no_duration), (1, timed)]);
        assert_eq!(scanned.title(0).unwrap().seconds, None);
        assert!(!match_title(&remembered_title(Some("00800.mpls"), None, "1,2,3", 0, TitleRole::Feature), scanned.title(0).unwrap()));
        assert!(match_title(&remembered_title(Some("00800.mpls"), None, "1,2,3", 3600, TitleRole::Feature), scanned.title(1).unwrap()));
        assert!(!match_title(&remembered_title(None, None, "1,2,3", 3600, TitleRole::Feature), scanned.title(1).unwrap()));
    }

    #[test]
    fn apply_titles_maps_every_matched_scan_title_to_its_role() {
        let scanned = pinned(FIREFLY_2);
        // In another order than the scan's: the match never uses title numbers or the order of the file.
        let remembered = remembered_with(vec![
            remembered_title(None, Some("11"), "1-4,5-9,10-14,15", 2628, episodes(1, &[7])),
            remembered_title(None, Some("01"), "1-5,6-9,10-14,15", 2631, episodes(1, &[4])),
            remembered_title(None, Some("02"), "1-5,6-10,11-14,15", 2559, episodes(1, &[5])),
            remembered_title(None, Some("03"), "1-5,6-9,10-14,15", 2629, episodes(1, &[6])),
            remembered_title(None, Some("05"), "1,2", 7, TitleRole::Ignored),
        ]);
        assert_eq!(
            apply_titles(&remembered, &scanned),
            BTreeMap::from([
                (0, &remembered.titles[1].role),
                (1, &remembered.titles[2].role),
                (2, &remembered.titles[3].role),
                (3, &remembered.titles[4].role),
                (5, &remembered.titles[0].role),
            ])
        );
    }

    #[test]
    fn a_remembered_title_is_used_once() {
        // Two scan titles that are the same playlist with the same map and duration.
        let same: &[(u32, &str)] = &[(9, "1:40:00"), (16, "00800.mpls"), (26, "1,2,3")];
        let scanned = blu_ray(&[(0, same), (1, same)]);
        let one = remembered_with(vec![remembered_title(Some("00800.mpls"), None, "1,2,3", 6000, TitleRole::Feature)]);
        assert_eq!(apply_titles(&one, &scanned), BTreeMap::from([(0, &one.titles[0].role)]));
        let two = remembered_with(vec![
            remembered_title(Some("00800.mpls"), None, "1,2,3", 6000, TitleRole::Feature),
            remembered_title(Some("00800.mpls"), None, "1,2,3", 6000, TitleRole::Cut { edition: "Extended Cut".to_string() }),
        ]);
        assert_eq!(apply_titles(&two, &scanned), BTreeMap::from([(0, &two.titles[0].role), (1, &two.titles[1].role)]));
    }

    // ---- the stream list (spec 5, the owner's ruling of 2026-12-01: remembered-stream-list design) ----

    /// A feature's attributes: playlist 00800.mpls, one hour.
    const FEATURE: &[(u32, &str)] = &[(9, "1:00:00"), (16, "00800.mpls"), (26, "1")];
    /// A second title's: playlist 00801.mpls, one hour.
    const SECOND: &[(u32, &str)] = &[(9, "1:00:00"), (16, "00801.mpls"), (26, "2")];
    /// Video, English DTS-HD MA 5.1, English stereo Dolby Digital and two identical English PGS streams.
    const FULL: &[&[(u32, &str)]] = &[VIDEO, ENG_DTS_HD_MA_6CH, ENG_AC3_2CH, ENG_PGS, ENG_PGS];
    /// `FULL` without its second PGS stream.
    const ONE_PGS: &[&[(u32, &str)]] = &[VIDEO, ENG_DTS_HD_MA_6CH, ENG_AC3_2CH, ENG_PGS];

    fn eng_dts_hd_ma_6() -> StreamSignature {
        StreamSignature { kind: StreamKind::Audio, language: Some("eng".to_string()), codec: Family::DtsHdMa, channels: Some(6), position: 0 }
    }

    /// A synthetic Blu-ray scan: each title given by its number, its attributes and its streams (stream n is `streams[n]`).
    fn disc_with(titles: &[(u32, &[(u32, &str)], &[&[(u32, &str)]])]) -> Disc {
        let numbered: Vec<Vec<(u32, &[(u32, &str)])>> = titles
            .iter()
            .map(|(_, _, streams)| streams.iter().enumerate().map(|(number, attrs)| (number as u32, *attrs)).collect())
            .collect();
        let rows: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            titles.iter().zip(&numbered).map(|(&(number, attrs, _), streams)| (number, attrs, streams.as_slice())).collect();
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &rows))).unwrap()
    }

    /// The feature 00800.mpls remembered with the list of `streams`.
    fn feature_remembered_for(streams: &[&[(u32, &str)]]) -> RememberedTitle {
        let mut title = remembered_title(Some("00800.mpls"), None, "1", 3600, TitleRole::Feature);
        title.streams = Some(stream_list(&title_with(streams).streams));
        title
    }

    /// The owner's answers for `FULL`'s two PGS streams: the first dropped, the second kept as regular.
    fn pgs_answers() -> Vec<SubtitleOverrideEntry> {
        vec![
            SubtitleOverrideEntry { signature: eng_pgs(0), action: SubtitleOverride::Drop, by: None },
            SubtitleOverrideEntry {
                signature: eng_pgs(1),
                action: SubtitleOverride::Keep { role: SubtitleRole::Regular },
                by: None,
            },
        ]
    }

    #[test]
    fn stream_list_names_the_audio_and_subtitle_streams_in_order() {
        let title = title_with(FULL);
        assert_eq!(stream_list(&title.streams), vec![eng_dts_hd_ma_6(), eng_ac3_2(0), eng_pgs(0), eng_pgs(1)]);
        assert_eq!(stream_list(&title_with(&[VIDEO]).streams), Vec::new());
    }

    #[test]
    fn a_title_remembered_without_a_list_is_the_same_streams_whatever_the_scan() {
        let without = remembered_title(Some("00800.mpls"), None, "1", 3600, TitleRole::Feature);
        assert_eq!(without.streams, None);
        assert!(same_streams(&without, &title_with(FULL).streams));
        assert!(same_streams(&without, &title_with(ONE_PGS).streams));
    }

    #[test]
    fn a_missing_an_added_and_a_changed_stream_differ() {
        let remembered = feature_remembered_for(FULL);
        assert!(same_streams(&remembered, &title_with(FULL).streams));
        // One of the two identical PGS streams is missing.
        assert!(!same_streams(&remembered, &title_with(ONE_PGS).streams));
        // A third identical PGS stream is added.
        assert!(!same_streams(&remembered, &title_with(&[VIDEO, ENG_DTS_HD_MA_6CH, ENG_AC3_2CH, ENG_PGS, ENG_PGS, ENG_PGS]).streams));
        // The stereo stream has six channels: another signature.
        assert!(!same_streams(&remembered, &title_with(&[VIDEO, ENG_DTS_HD_MA_6CH, ENG_AC3, ENG_PGS, ENG_PGS]).streams));
        // A list remembered for no audio or subtitle stream differs from a scan that has some, and the other way round.
        assert!(!same_streams(&feature_remembered_for(&[VIDEO]), &title_with(FULL).streams));
        assert!(!same_streams(&remembered, &title_with(&[VIDEO]).streams));
    }

    #[test]
    fn the_same_streams_in_another_order_are_the_same() {
        let remembered = feature_remembered_for(FULL);
        assert!(same_streams(&remembered, &title_with(&[VIDEO, ENG_AC3_2CH, ENG_DTS_HD_MA_6CH, ENG_PGS, ENG_PGS]).streams));
        assert!(same_streams(&remembered, &title_with(&[ENG_PGS, VIDEO, ENG_DTS_HD_MA_6CH, ENG_PGS, ENG_AC3_2CH]).streams));
    }

    #[test]
    fn track_answers_gives_the_matched_title_or_says_the_list_differs() {
        let mut second = remembered_title(Some("00801.mpls"), None, "2", 3600, TitleRole::Cut { edition: "Extended Cut".to_string() });
        second.streams = Some(stream_list(&title_with(FULL).streams));
        second.subtitles = pgs_answers();
        let mut feature = feature_remembered_for(FULL);
        feature.subtitles = pgs_answers();
        let remembered = remembered_with(vec![feature, second]);
        let third: &[(u32, &str)] = &[(9, "0:10:00"), (16, "00802.mpls"), (26, "3")];

        let unchanged = disc_with(&[(0, FEATURE, FULL), (1, SECOND, FULL), (2, third, FULL)]);
        assert_eq!(track_answers(&remembered, &unchanged, 0), TrackAnswers::Given(&remembered.titles[0]));
        assert_eq!(track_answers(&remembered, &unchanged, 1), TrackAnswers::Given(&remembered.titles[1]));
        // No remembered title matches scan title 2, and the scan has no title 7.
        assert_eq!(track_answers(&remembered, &unchanged, 2), TrackAnswers::Unmatched);
        assert_eq!(track_answers(&remembered, &unchanged, 7), TrackAnswers::Unmatched);

        // The second rip's scan lacks one PGS stream of the feature: only the feature's list differs.
        let lacking = disc_with(&[(0, FEATURE, ONE_PGS), (1, SECOND, FULL)]);
        assert_eq!(track_answers(&remembered, &lacking, 0), TrackAnswers::Differ);
        assert_eq!(track_answers(&remembered, &lacking, 1), TrackAnswers::Given(&remembered.titles[1]));

        // A file written before the list existed gives its answers whatever the scan lists.
        let mut old = remembered_title(Some("00800.mpls"), None, "1", 3600, TitleRole::Feature);
        old.subtitles = pgs_answers();
        let before = remembered_with(vec![old]);
        assert_eq!(track_answers(&before, &lacking, 0), TrackAnswers::Given(&before.titles[0]));
    }

    /// A remembered title that holds no track answer (an ignored title, or one remembered without a decision) has
    /// nothing that could land on another stream: its list never makes a scan title differ.
    #[test]
    fn a_title_remembered_without_a_track_answer_never_differs() {
        let ignored = RememberedTitle { role: TitleRole::Ignored, ..feature_remembered_for(FULL) };
        assert!(ignored.audio.is_empty() && ignored.subtitles.is_empty());
        let remembered = remembered_with(vec![ignored]);
        let lacking = disc_with(&[(0, FEATURE, ONE_PGS)]);
        assert!(!same_streams(&remembered.titles[0], &lacking.title(0).unwrap().streams));
        assert_eq!(track_answers(&remembered, &lacking, 0), TrackAnswers::Given(&remembered.titles[0]));
        // One answer is enough for the list to count.
        let mut answered = feature_remembered_for(FULL);
        answered.audio = vec![AudioOverrideEntry { signature: eng_ac3_2(0), action: AudioOverride::Drop, by: None }];
        let remembered = remembered_with(vec![answered]);
        assert_eq!(track_answers(&remembered, &lacking, 0), TrackAnswers::Differ);
    }

    #[test]
    fn a_remembered_title_without_a_list_writes_no_streams_key_and_reads_back() {
        let without = remembered_title(Some("00800.mpls"), None, "1", 3600, TitleRole::Feature);
        let value = serde_json::to_value(&without).unwrap();
        assert!(value.get("streams").is_none(), "{value}");
        assert_eq!(serde_json::from_value::<RememberedTitle>(value).unwrap(), without);

        let with = feature_remembered_for(FULL);
        let value = serde_json::to_value(&with).unwrap();
        assert_eq!(value["streams"].as_array().map(Vec::len), Some(4), "{value}");
        // The list is written after the role and before the answers.
        let text = json_of(&with);
        let at = |key: &str| text.find(key).unwrap_or_else(|| panic!("{key} is not in {text}"));
        assert!(at(r#""role""#) < at(r#""streams""#) && at(r#""streams""#) < at(r#""audio""#), "{text}");
        round_trips(&with);
    }
}
