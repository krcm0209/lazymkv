//! The streams a rip left out (design spec 6.2 step 7 "Removed streams"). MakeMKV makes a forced-only subtitle stream
//! from each subtitle stream of a Blu-ray and leaves the empty ones out of the file. It says so (`MSG:4047`) only under
//! some of its own settings, and not as it is installed. So the log's lines are the answer when there are any, and
//! otherwise the file is: a forced-only stream it lacks counts as removed, when only one reading of its subtitle tracks
//! fits. When more than one fits, none is taken, and the rip fails as it stands: a question, not a guess. No other
//! stream ever counts as removed. The rulings and the known limits are in `docs/phase5/empty-forced-only-tracks.md`.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{expected_tracks, rip_differences, ExpectedTrack};
use crate::disc::{StreamKind, Title};
use crate::reconcile::removed_streams;
use crate::recording::files::{FileHeader, MkvTrack};

/// What a rip left out.
#[derive(Default)]
pub(super) struct Removed {
    /// The places of the removed streams over the selection from 0, as `MSG:4047` counts them.
    pub(super) positions: BTreeSet<i64>,
    /// The `unchecked` sentence for removals that the file shows and no message names.
    pub(super) unsaid: Option<String>,
    /// The `mismatches` sentence for missing forced-only tracks of which nothing shows which ones they are.
    pub(super) unclear: Option<String>,
}

/// What the rip of `title` with `selection` left out: the `MSG:4047` lines of `rip_log` when it has any, else the
/// forced-only streams that `ident` lacks. Without a header only the log speaks.
pub(super) fn removed(title: &Title, ident: Option<&FileHeader>, selection: &[u32], rip_log: Option<&str>) -> Removed {
    let named = rip_log.map(removed_streams).unwrap_or_default();
    match ident {
        Some(ident) if named.is_empty() => missing_forced_only(title, ident, selection),
        _ => Removed { positions: named, ..Removed::default() },
    }
}

/// The scan streams the rip left out (`removed`), an index of the log beyond the selection naming none. The file's
/// `header` is None before the title is there. Spec 6.2 step 7 "Removed streams", 9.4 message 4047.
pub fn removed_scan_streams(
    title: &Title,
    header: Option<&FileHeader>,
    selection: &[u32],
    rip_log: Option<&str>,
) -> BTreeSet<u32> {
    removed(title, header, selection, rip_log)
        .positions
        .into_iter()
        .filter_map(|index| usize::try_from(index).ok().and_then(|i| selection.get(i).copied()))
        .collect()
}

/// The forced-only streams of `selection` that the file lacks, read from its subtitle tracks alone.
fn missing_forced_only(title: &Title, ident: &FileHeader, selection: &[u32]) -> Removed {
    let mut listed = expected_tracks(title, selection, &BTreeSet::new());
    listed.retain(|track| track.kind == StreamKind::Subtitles);
    let held: Vec<&MkvTrack> =
        ident.tracks.iter().filter(|track| track.r#type == StreamKind::Subtitles.as_str()).collect();
    let forced_only = listed.iter().filter(|track| track.flags.derived_forced_only()).count();
    let missing = listed.len().saturating_sub(held.len());
    if missing == 0 || missing > forced_only {
        return Removed::default();
    }
    match reading(&listed, &held) {
        Reading::One(streams) => Removed {
            positions: (0..).zip(selection).filter(|(_, stream)| streams.contains(stream)).map(|(at, _)| at).collect(),
            unsaid: Some(unsaid(&streams)),
            unclear: None,
        },
        Reading::Several => Removed {
            unclear: Some(format!(
                "subtitles: the file lacks {missing} of the {forced_only} forced-only tracks, and nothing shows which"
            )),
            ..Removed::default()
        },
        Reading::None => Removed::default(),
    }
}

/// The sentence for `streams`, the forced-only streams that the file lacks.
fn unsaid(streams: &[u32]) -> String {
    let numbers: Vec<String> = streams.iter().map(u32::to_string).collect();
    let (noun, end) = if streams.len() == 1 { ("stream", "it counts") } else { ("streams", "they count") };
    format!(
        "subtitles: the file lacks the forced-only {noun} {}, and no message says so; {end} as empty",
        numbers.join(", ")
    )
}

/// How the file's subtitle tracks can be read against the scan's.
enum Reading {
    /// No choice of missing forced-only streams explains the file.
    None,
    /// One choice does: the streams that are missing.
    One(Vec<u32>),
    /// More than one does.
    Several,
}

/// The ways to leave forced-only streams out of `listed` so that the rest are the tracks `held`, in order. Every other
/// stream must be there.
fn reading(listed: &[ExpectedTrack], held: &[&MkvTrack]) -> Reading {
    // ways[i][j]: how many ways the streams from i on give the tracks from j on, counted no further than 2.
    let mut ways = vec![vec![0_u8; held.len() + 1]; listed.len() + 1];
    ways[listed.len()][held.len()] = 1;
    for (i, stream) in listed.iter().enumerate().rev() {
        for j in 0..=held.len() {
            let left_out = if stream.flags.derived_forced_only() { ways[i + 1][j] } else { 0 };
            let there = if fits(stream, held, j) { ways[i + 1][j + 1] } else { 0 };
            ways[i][j] = (left_out + there).min(2);
        }
    }
    match ways[0][0] {
        0 => Reading::None,
        1 => {
            let (mut missing, mut j) = (Vec::new(), 0);
            for (i, stream) in listed.iter().enumerate() {
                if stream.flags.derived_forced_only() && ways[i + 1][j] == 1 {
                    missing.push(stream.stream);
                } else {
                    j += 1;
                }
            }
            Reading::One(missing)
        }
        _ => Reading::Several,
    }
}

/// Whether track `j` of `held` can be `stream`: its codec and language are the stream's, and where its source and that
/// of the track before it are known, they are the same exactly when the stream is forced-only. MakeMKV writes a
/// forced-only stream right after the stream it was made from, and both come from one stream of the disc.
fn fits(stream: &ExpectedTrack, held: &[&MkvTrack], j: usize) -> bool {
    let Some(track) = held.get(j) else {
        return false;
    };
    let before = j.checked_sub(1).and_then(|before| source(held[before]));
    let of_the_track_before = before.zip(source(track)).map(|(before, own)| before == own);
    of_the_track_before.is_none_or(|same| same == stream.flags.derived_forced_only())
        && rip_differences(stream, track).mismatches.is_empty()
}

/// The disc's stream a track was made from: MakeMKV's statistics tag `SOURCE_ID`. None when absent or blank (a problem
/// report blanks it).
fn source(track: &MkvTrack) -> Option<&str> {
    track.properties.get("tag_source_id").and_then(Value::as_str).map(str::trim).filter(|source| !source.is_empty())
}
