//! FFmpeg's copy of a rip's tracks (FM-R6): the kept tracks into the finished file, and the subtitle tracks into a file
//! of their own. The arguments of both, and their runs through `crate::run`: below normal priority, recorded, and with
//! a pause of `limits.after_kill` after a kill (S56).

use std::io;
use std::path::Path;
use std::time::Duration;

use lazymkv_core::disc::StreamKind;
use lazymkv_core::ipc::CANCELLED;
use lazymkv_core::lang::bibliographic;
use lazymkv_core::recording::files::FileHeader;
use lazymkv_core::tracks::layout::{Layout, OutputTrack};
use lazymkv_core::verify::VerifyReport;

use crate::copy_check::TrackPair;
use crate::ffmpeg::ceiling_passed;
use crate::record::{Keep, LineAction, RunResult, ToolCtx};
use crate::run::{
    code_text, cut_short_in, error_in, first_said, mark_and_text, not_read_to_its_end, run_paused, run_while_moving,
    Moving,
};

/// The message of a final file's copy killed because its size had not grown for `limits.no_line` (FM-R13). Def: FM-4.
/// Use: FM-4, FM-12.
pub const COPY_STALLED: &str = "ffmpeg wrote nothing for stall_timeout_s and was killed";

/// How both copies begin, up to the rip's path. `-y`, since FFmpeg otherwise leaves an old file as it is and ends with
/// exit code 0 (FM-R7). `-xerror` ends the run at an error that FFmpeg would pass over, a sound time that steps back
/// among them (FM-R9). `level+verbose` is there for its report of what it read and wrote (FM-R16), and the progress
/// comes on standard output (FM-R11). `+noparse` keeps TrueHD's times as they are.
const START: [&str; 14] = [
    "-hide_banner", "-nostdin", "-y", "-xerror", "-loglevel", "level+verbose", "-nostats", "-stats_period", "2",
    "-progress", "pipe:1", "-fflags", "+noparse", "-i",
];

/// The tracks as they are: all their packets with their bytes and times, and their default marks. Without `-copyinkf`
/// FFmpeg leaves out every packet of a track before the first one marked as a place to start from, and ends with exit
/// code 0 and no word of it (FM-R10).
const AS_THEY_ARE: [&str; 8] =
    ["-c", "copy", "-copyinkf", "-copyts", "-avoid_negative_ts", "disabled", "-default_mode", "passthrough"];

/// How both copies end, up to the path of the new file. Without `-autobsf` FFmpeg's writer joins subtitle pictures
/// that are spread over several blocks (FM-R10).
const END: [&str; 4] = ["-fflags", "-autobsf", "-f", "matroska"];

/// Gives FFmpeg an order of decoding that never makes it change a picture's time. Matroska stores no such order, and
/// lazymkv's FFmpeg has no decoder to find it out.
const DECODING_ORDER: &str = r"setts=pts=PTS:dts=if(isnan(PREV_OUTDTS)\,PTS-500\,max(PREV_OUTDTS+1\,PTS-500))";

/// The common part of both copies: the tracks `ids` of `raw`, in that order, into `to`. A track's number in the header
/// is taken for FFmpeg's stream number. The two are the same because MakeMKV writes video, sound and subtitle tracks
/// and nothing else, no attachment that FFmpeg would count too (FM-R15). `options` are those of the single tracks.
fn copy_args(raw: &Path, ids: &[i64], chapters: bool, options: Vec<String>, to: &Path) -> Vec<String> {
    let mut args: Vec<String> = START.into_iter().map(String::from).collect();
    args.push(raw.display().to_string());
    for id in ids {
        args.extend(["-map".to_string(), format!("0:{id}")]);
    }
    args.extend(AS_THEY_ARE.into_iter().map(String::from));
    args.extend(["-map_chapters".to_string(), if chapters { "0" } else { "-1" }.to_string()]);
    args.extend(options);
    args.extend(END.into_iter().map(String::from));
    args.push(to.display().to_string());
    args
}

/// The tracks of `layout` in the rip and in the finished file, in the layout's order. `staged` maps each layout stream
/// to the raw file's track (S60); `Err` when a stream has none. Def: FM-13. Use: FM-13.
pub fn track_pairs(layout: &Layout, staged: &VerifyReport) -> Result<Vec<TrackPair>, String> {
    let pair = |(finished, track): (u32, &OutputTrack)| {
        let raw = staged.pairs.iter().find(|(stream, _)| *stream == track.stream).and_then(|(_, id)| *id);
        let rip = raw.and_then(|id| u32::try_from(id).ok());
        let rip = rip.ok_or_else(|| format!("stream {} has no track in the staged file", track.stream))?;
        Ok(TrackPair { rip, finished, kind: track.kind })
    };
    (0..).zip(&layout.tracks).map(pair).collect()
}

/// The arguments of the copy of one staged title into its finished file (design part 5.7 step 13; spec 8.10): the
/// layout's tracks in the layout's order, each with its language in the form that Matroska asks for (FM-R2), its name
/// and all its marks, so that nothing MakeMKV wrote is left over (FM-R8), and the chapters when the layout keeps them.
/// `staged` gives each layout stream's track in the raw file (`track_pairs`); it gives `Err` when its tracks did not
/// match the scan title or a layout stream has no track. `header` is the rip's: it says which video tracks get
/// `DECODING_ORDER`, see `order_filters` (FM-R12). Def: FM-4. Changed: FM-12. Use: FM-6, FM-12.
pub fn final_args(
    partial: &Path,
    layout: &Layout,
    staged: &VerifyReport,
    header: &FileHeader,
    raw: &Path,
) -> Result<Vec<String>, String> {
    if !staged.tracks_ok {
        return Err("the staged file's tracks did not match its scan title, so no track ID is known".to_string());
    }
    let ids: Vec<i64> = track_pairs(layout, staged)?.iter().map(|pair| pair.rip.into()).collect();
    let mut options = order_filters(layout, &ids, header)?;
    for (place, track) in layout.tracks.iter().enumerate() {
        options.extend([
            format!("-metadata:s:{place}"),
            format!("language={}", bibliographic(track.language.as_deref().unwrap_or("und"))),
            format!("-metadata:s:{place}"),
            format!("title={}", track.name.as_deref().unwrap_or("")),
            format!("-disposition:{place}"),
            marks(track),
        ]);
    }
    Ok(copy_args(raw, &ids, layout.chapters_kept, options, partial))
}

/// `DECODING_ORDER` for each video track of the layout that is not VC-1 by the rip's header (FM-R12, FM-R26); `ids` are
/// the layout's tracks in the rip. FFmpeg takes the times of a VC-1 track for decoding times. With the filter it would
/// write wrong ones and end as if all were well; without it they come out as they are, or the copy fails. The number
/// behind `-bsf:v:` counts the video tracks of the new file: an extra is kept whole, so it can hold several, or none.
/// `Err` when the header does not name a video track of the layout: the answer is not guessed.
fn order_filters(layout: &Layout, ids: &[i64], header: &FileHeader) -> Result<Vec<String>, String> {
    let videos = layout.tracks.iter().zip(ids).filter(|(track, _)| track.kind == StreamKind::Video);
    let mut options = Vec::new();
    for (place, (_, id)) in videos.enumerate() {
        let track = header.tracks.iter().find(|track| track.id == *id && track.r#type == "video").ok_or_else(|| {
            format!("the rip's header names no video track {id}, so it is not known how to copy its times")
        })?;
        if track.codec != "VC-1" {
            options.extend([format!("-bsf:v:{place}"), DECODING_ORDER.to_string()]);
        }
    }
    Ok(options)
}

/// The track's marks as `-disposition` takes them, `0` for none. The last two are a sound track's alone (the
/// what-to-keep design, part 9.4).
fn marks(track: &OutputTrack) -> String {
    let sound = track.kind == StreamKind::Audio;
    let marks: Vec<&str> = [
        ("default", track.default),
        ("forced", track.forced),
        ("hearing_impaired", track.hearing_impaired),
        ("original", track.original),
        ("comment", sound && track.commentary),
        ("visual_impaired", sound && track.visual_impaired),
    ]
    .into_iter()
    .filter_map(|(mark, set)| set.then_some(mark))
    .collect();
    if marks.is_empty() { "0".to_string() } else { marks.join("+") }
}

/// The arguments of step 10's subtitle file (design part 5.7 step 10): the subtitle tracks `ids` of `raw`, in that
/// order, and nothing else, as they are in the rip. Def: FM-4. Use: FM-6, FM-12.
pub fn evidence_args(evidence: &Path, ids: &[i64], raw: &Path) -> Vec<String> {
    copy_args(raw, ids, false, Vec::new(), evidence)
}

/// The bytes written so far, from a line of `-progress`: `total_size=1234`, with spaces around the number or the line
/// allowed. None for `N/A` and for every other line (FM-R11). Def: FM-4. Use: FM-4.
pub fn copied_bytes(line: &str) -> Option<u64> {
    let digits = line.trim().strip_prefix("total_size=")?.trim();
    // `parse` alone would take a sign.
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The final file's copy with the arguments of `final_args`, with no time limit, recorded into `out`. Each time the
/// new file has grown, its size over `raw_bytes`, at most 1, goes to `ctx.on_progress`; none does when `raw_bytes` is
/// 0 (FM-R11). `Err` holds, in this order: `CANCELLED`; `COPY_STALLED` when the file has not grown for
/// `limits.no_line` (FM-R13); for any exit code but 0 `ffmpeg exited with code <c>`, and behind it ` (<text>)` when the
/// errors name a reason, or the sentence of a full disk, see `copied_whole`; the sentence of `not_read_to_its_end` for
/// the rip (FM-R9); and `ffmpeg changed times while it copied (<text>)` (FM-R17). Def: FM-4. Use: FM-6, FM-12.
pub fn copy_final(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    raw_bytes: u64,
    out: &Path,
) -> io::Result<Result<(), String>> {
    let mut largest = 0;
    let ended = run_while_moving(ctx, program, args, out, Keep::All, &mut |line| {
        // FFmpeg prints its progress on a timer, so a line alone does not say that the copy moved on.
        let Some(bytes) = copied_bytes(line).filter(|bytes| *bytes > largest) else { return false };
        largest = bytes;
        if raw_bytes > 0 {
            (ctx.on_progress)((bytes as f64 / raw_bytes as f64).min(1.0));
        }
        true
    })?;
    let run = match ended {
        Moving::Cancelled => return Ok(Err(CANCELLED.to_string())),
        Moving::Stalled => return Ok(Err(COPY_STALLED.to_string())),
        Moving::Ended(run) => run,
    };
    if let Err(message) = copied_whole(&run, args, out) {
        return Ok(Err(message));
    }
    Ok(match first_said(out, changed_time_in)? {
        Some(said) => Err(format!("ffmpeg changed times while it copied ({said})")),
        None => Ok(()),
    })
}

/// The subtitle file's copy with the arguments of `evidence_args`, recorded into `out` and killed once `ceiling` has
/// passed since its start. It reports no progress, and a size that does not grow is no fault: with few subtitles
/// FFmpeg may read tens of GB before it writes a byte (FM-R14). `Err` holds `CANCELLED`, `ceiling_passed`'s sentence,
/// or what `copy_final` says of the exit code and of a rip that was not read to its end. A changed time with exit code
/// 0 is no fault here. Def: FM-4. Use: FM-6, FM-12.
pub fn copy_subtitles(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    ceiling: Duration,
    out: &Path,
) -> io::Result<Result<(), String>> {
    let run = run_paused(ctx, program, args, out, Some(ceiling), &mut |_| LineAction::Continue)?;
    Ok(if run.cancelled {
        Err(CANCELLED.to_string())
    } else if run.timed_out {
        Err(ceiling_passed(program, ceiling))
    } else {
        copied_whole(&run, args, out)
    })
}

/// What both copies ask of a run that ended by itself: exit code 0, and that the rip, the argument after `-i`, was read
/// to its end. Behind any other exit code stands the first reason in the record of errors, a read that stopped early
/// (FM-R9) or a changed time (FM-R17): `ffmpeg exited with code 234 (Non-monotonic DTS)`. That is FFmpeg's -22, and
/// Windows shows it as -22. Without a reason, or without the record, the code stands alone. A full disk has a sentence
/// of its own, wherever `NO_ROOM` stands among the errors.
fn copied_whole(run: &RunResult, args: &[String], out: &Path) -> Result<(), String> {
    if run.exit_code != Some(0) {
        let no_room = |line: &str| error_in(line).filter(|text| text.contains(NO_ROOM)).map(|_| NO_ROOM);
        if let Ok(Some(_)) = first_said(out, no_room) {
            return Err("there was no room left where ffmpeg was writing the new file".to_string());
        }
        let failed = format!("ffmpeg exited with code {}", code_text(run.exit_code));
        return Err(match first_said(out, |line| cut_short_in(line).or_else(|| changed_time_in(line))) {
            Ok(Some(said)) => format!("{failed} ({said})"),
            Ok(None) | Err(_) => failed,
        });
    }
    let raw = args.iter().skip_while(|arg| *arg != "-i").nth(1).map_or(Path::new(""), Path::new);
    not_read_to_its_end("ffmpeg", raw, out).map_or(Ok(()), Err)
}

/// What FFmpeg says of a full disk, in several lines of errors.
const NO_ROOM: &str = "No space left on device";

/// What FFmpeg writes when it changes a time (FM-R17), as in `Invalid DTS: 82 PTS: 42, replacing by guess` and in
/// `Non-monotonic DTS; previous: 875, current: 873; changing to 875`. With `-xerror` the second ends the run with an
/// error.
const CHANGED_TIMES: [&str; 2] = ["replacing by guess", "Non-monotonic DTS"];

/// The text of `CHANGED_TIMES` in one line of errors, which is marked `[warning]` or higher or has no mark: a track's
/// name stands in a line marked `[info]`.
fn changed_time_in(line: &str) -> Option<&'static str> {
    let (mark, text) = mark_and_text(line);
    if !matches!(mark, None | Some("warning" | "error" | "fatal" | "panic")) {
        return None;
    }
    CHANGED_TIMES.into_iter().find(|said| text.contains(said))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::with_suffix;
    use crate::testutil::temp_dir;
    use lazymkv_core::recording::files::MkvTrack;
    use lazymkv_core::tracks::layout::OutputTrack;

    /// A track with every mark off.
    fn track(stream: u32, kind: StreamKind, language: Option<&str>, name: Option<&str>) -> OutputTrack {
        OutputTrack {
            stream, kind, language: language.map(str::to_string), name: name.map(str::to_string), default: false,
            forced: false, hearing_impaired: false, original: false, commentary: false, visual_impaired: false,
        }
    }

    fn staged(pairs: &[(u32, Option<i64>)], tracks_ok: bool) -> VerifyReport {
        VerifyReport {
            duration_ok: true, expected_seconds: 7150.0, file_seconds: 7150.0, chapters_ok: true, scan_chapters: 12,
            file_chapters: 12, tracks_ok, pairs: pairs.to_vec(), extra_tracks: vec![], unknown_removed: vec![],
            mismatches: vec![], unchecked: vec![], read_errors: vec![], ok: tracks_ok,
        }
    }

    /// The rip's header with these tracks: number, kind, codec.
    fn header(tracks: &[(i64, &str, &str)]) -> FileHeader {
        let track = |(id, kind, codec): &(i64, &str, &str)| MkvTrack {
            id: *id, r#type: kind.to_string(), codec: codec.to_string(), properties: Default::default(),
        };
        FileHeader { tracks: tracks.iter().map(track).collect(), chapters: vec![], container: Default::default() }
    }

    fn args_of(layout: &Layout, staged: &VerifyReport, header: &FileHeader) -> Result<Vec<String>, String> {
        final_args(Path::new("film.mkv.partial"), layout, staged, header, Path::new("raw.mkv"))
    }

    /// The check after the copy and the copy's arguments take the tracks from one place.
    #[test]
    fn each_kept_track_has_its_number_in_both_files() {
        let tracks = vec![track(0, StreamKind::Video, None, None), track(5, StreamKind::Subtitles, None, None),
            track(2, StreamKind::Audio, None, None)];
        let layout = Layout { tracks, chapters_kept: true };
        let pair = |rip: u32, finished: u32, kind: StreamKind| TrackPair { rip, finished, kind };
        let film = [(0, Some(0)), (1, Some(1)), (2, Some(3)), (3, None), (5, Some(4))];
        assert_eq!(track_pairs(&layout, &staged(&film, true)),
            Ok(vec![pair(0, 0, StreamKind::Video), pair(4, 1, StreamKind::Subtitles), pair(3, 2, StreamKind::Audio)]));
        for lacking in [&[(0, Some(0)), (2, Some(3))][..], &[(0, Some(0)), (2, Some(3)), (5, None)]] {
            let refused = track_pairs(&layout, &staged(lacking, true)).unwrap_err();
            assert_eq!(refused, "stream 5 has no track in the staged file");
        }
    }

    #[test]
    fn the_final_files_arguments() {
        let layout = Layout {
            tracks: vec![
                OutputTrack { default: true, ..track(0, StreamKind::Video, None, None) },
                OutputTrack {
                    default: true, original: true,
                    ..track(2, StreamKind::Audio, Some("fra"), Some("DTS-HD MA 5.1"))
                },
                OutputTrack {
                    commentary: true, visual_impaired: true,
                    ..track(1, StreamKind::Audio, Some("eng"), Some("Commentary = by the crew"))
                },
                OutputTrack {
                    forced: true, hearing_impaired: true,
                    ..track(4, StreamKind::Subtitles, Some("eng"), Some("English (Forced)"))
                },
            ],
            chapters_kept: true,
        };
        // Stream 3 is not in the rip, so stream 4 is track 3 there.
        let staged = staged(&[(0, Some(0)), (1, Some(1)), (2, Some(2)), (3, None), (4, Some(3))], true);
        let header = header(&[(0, "video", "AVC/H.264/MPEG-4p10"), (1, "audio", "AC-3")]);
        assert_eq!(args_of(&layout, &staged, &header).unwrap(), [
            "-hide_banner", "-nostdin", "-y", "-xerror", "-loglevel", "level+verbose", "-nostats",
            "-stats_period", "2", "-progress", "pipe:1",
            "-fflags", "+noparse", "-i", "raw.mkv",
            "-map", "0:0", "-map", "0:2", "-map", "0:1", "-map", "0:3",
            "-c", "copy", "-copyinkf", "-copyts", "-avoid_negative_ts", "disabled",
            "-default_mode", "passthrough", "-map_chapters", "0",
            "-bsf:v:0", "setts=pts=PTS:dts=if(isnan(PREV_OUTDTS)\\,PTS-500\\,max(PREV_OUTDTS+1\\,PTS-500))",
            "-metadata:s:0", "language=und", "-metadata:s:0", "title=", "-disposition:0", "default",
            "-metadata:s:1", "language=fre", "-metadata:s:1", "title=DTS-HD MA 5.1",
            "-disposition:1", "default+original",
            "-metadata:s:2", "language=eng", "-metadata:s:2", "title=Commentary = by the crew",
            "-disposition:2", "comment+visual_impaired",
            "-metadata:s:3", "language=eng", "-metadata:s:3", "title=English (Forced)",
            "-disposition:3", "forced+hearing_impaired",
            "-fflags", "-autobsf", "-f", "matroska", "film.mkv.partial",
        ]);
    }

    #[test]
    fn no_chapters_and_no_marks() {
        let layout = Layout {
            tracks: vec![
                track(0, StreamKind::Video, None, None),
                // The last two marks are a sound track's alone (the what-to-keep design, part 9.4).
                OutputTrack {
                    commentary: true, visual_impaired: true, ..track(1, StreamKind::Subtitles, None, None)
                },
            ],
            chapters_kept: false,
        };
        let header = header(&[(0, "video", "HEVC/H.265/MPEG-H"), (1, "subtitles", "HDMV PGS")]);
        let args = args_of(&layout, &staged(&[(0, Some(0)), (1, Some(1))], true), &header).unwrap();
        let after = |flag: &str| -> Vec<&str> {
            args.windows(2).filter(|pair| pair[0] == flag).map(|pair| pair[1].as_str()).collect()
        };
        assert_eq!(after("-map_chapters"), ["-1"]);
        assert_eq!((after("-disposition:0"), after("-disposition:1")), (vec!["0"], vec!["0"]));
        assert_eq!(after("-metadata:s:1"), ["language=und", "title="]);
    }

    /// The filters among `args`, by the pictures' place in the new file.
    fn filters(args: &[String]) -> Vec<(&str, &str)> {
        let pairs = args.windows(2).filter(|pair| pair[0].starts_with("-bsf"));
        pairs.map(|pair| (pair[0].as_str(), pair[1].as_str())).collect()
    }

    /// FM-R12: with the filter FFmpeg would write wrong times for VC-1 and end as if all were well.
    #[test]
    fn vc1_is_copied_without_the_filter() {
        let layout = Layout { tracks: vec![track(0, StreamKind::Video, None, None)], chapters_kept: true };
        let staged = staged(&[(0, Some(0)), (1, Some(1))], true);
        let args = |first: &str, second: &str| {
            args_of(&layout, &staged, &header(&[(0, "video", first), (1, "video", second)])).unwrap()
        };
        let mut without = args("MPEG-1/2", "MPEG-1/2");
        let at = without.iter().position(|arg| arg == "-bsf:v:0").unwrap();
        without.drain(at..at + 2);
        assert_eq!(args("VC-1", "MPEG-1/2"), without, "nothing else differs");
        let film = args("MPEG-1/2", "VC-1");
        assert_eq!(filters(&film), [("-bsf:v:0", DECODING_ORDER)], "a VC-1 track that is not kept does not matter");
    }

    /// FM-R26: an extra keeps every track of its rip, so it can hold two kinds of picture. The number behind `-bsf:v:`
    /// counts the pictures of the new file, whatever stands between them.
    #[test]
    fn each_picture_track_has_its_own_filter() {
        let layout = |streams: &[u32]| {
            let kind = |stream: u32| if stream == 1 { StreamKind::Audio } else { StreamKind::Video };
            let tracks = streams.iter().map(|stream| track(*stream, kind(*stream), None, None)).collect();
            Layout { tracks, chapters_kept: true }
        };
        let staged = staged(&[(0, Some(0)), (1, Some(1)), (2, Some(2))], true);
        let args = |streams: &[u32], first: &str, second: &str| {
            let header = header(&[(0, "video", first), (1, "audio", "AC-3"), (2, "video", second)]);
            args_of(&layout(streams), &staged, &header).unwrap()
        };
        let h264 = "AVC/H.264/MPEG-4p10";
        assert_eq!(filters(&args(&[0, 1, 2], h264, "MPEG-1/2")),
            [("-bsf:v:0", DECODING_ORDER), ("-bsf:v:1", DECODING_ORDER)]);
        assert_eq!(filters(&args(&[0, 1, 2], "VC-1", h264)), [("-bsf:v:1", DECODING_ORDER)]);
        assert_eq!(filters(&args(&[0, 1, 2], h264, "VC-1")), [("-bsf:v:0", DECODING_ORDER)]);
        assert_eq!(filters(&args(&[1, 2, 0], h264, "VC-1")), [("-bsf:v:1", DECODING_ORDER)]);
        assert_eq!(filters(&args(&[0, 1, 2], "VC-1", "VC-1")), []);
    }

    /// FM-R26: sound alone has no pictures whose times could change.
    #[test]
    fn a_title_without_pictures_is_copied_without_the_filter() {
        let layout = Layout { tracks: vec![track(1, StreamKind::Audio, None, None)], chapters_kept: true };
        let args = args_of(&layout, &staged(&[(1, Some(0))], true), &header(&[(0, "audio", "FLAC")])).unwrap();
        assert_eq!(filters(&args), []);
        assert!(args.windows(2).any(|pair| pair == ["-map", "0:0"]), "{args:?}");
    }

    #[test]
    fn a_stream_without_a_track_is_refused() {
        let layout = |kind: StreamKind| Layout { tracks: vec![track(2, kind, None, None)], chapters_kept: true };
        let film = header(&[(0, "video", "MPEG-1/2"), (2, "audio", "VC-1")]);
        let refused = |kind: StreamKind, id: Option<i64>, tracks_ok: bool, header: &FileHeader| {
            args_of(&layout(kind), &staged(&[(2, id)], tracks_ok), header).unwrap_err()
        };
        assert_eq!(refused(StreamKind::Audio, None, true, &film), "stream 2 has no track in the staged file");
        assert_eq!(refused(StreamKind::Audio, Some(2), false, &film),
            "the staged file's tracks did not match its scan title, so no track ID is known");
        // Whether the pictures are VC-1 is never guessed.
        let unknown = "the rip's header names no video track 2, so it is not known how to copy its times";
        assert_eq!(refused(StreamKind::Video, Some(2), true, &film), unknown);
        assert_eq!(refused(StreamKind::Video, Some(2), true, &header(&[])), unknown);
    }

    #[test]
    fn the_subtitle_files_arguments() {
        assert_eq!(evidence_args(Path::new("t00.mks"), &[4, 3], Path::new("raw.mkv")), [
            "-hide_banner", "-nostdin", "-y", "-xerror", "-loglevel", "level+verbose", "-nostats",
            "-stats_period", "2", "-progress", "pipe:1",
            "-fflags", "+noparse", "-i", "raw.mkv",
            "-map", "0:4", "-map", "0:3",
            "-c", "copy", "-copyinkf", "-copyts", "-avoid_negative_ts", "disabled",
            "-default_mode", "passthrough", "-map_chapters", "-1",
            "-fflags", "-autobsf", "-f", "matroska", "t00.mks",
        ]);
    }

    #[test]
    fn copied_bytes_reads_the_size_alone() {
        for (line, bytes) in [
            ("total_size=56113", Some(56113)),
            ("total_size=0", Some(0)),
            (" total_size=   56113 ", Some(56113)),
            ("total_size=56113\r", Some(56113)),
            ("total_size=N/A", None),
            ("total_size=", None),
            ("total_size=-1", None),
            ("total_size=+1", None),
            ("total_size=99999999999999999999", None),
            ("out_time=00:00:02.000000", None),
            ("out_time_us=56113", None),
            ("", None),
        ] {
            assert_eq!(copied_bytes(line), bytes, "{line:?}");
        }
    }

    /// Both copies ask `copied_whole`. The recorder always makes a record of errors, so only here can it be missing.
    #[test]
    fn an_exit_code_stands_alone_without_a_record_of_errors() {
        let out = temp_dir("copy-no-record").join("copy.txt");
        let run = |exit_code: i32| RunResult {
            exit_code: Some(exit_code), lines: 0, elapsed_ms: 0, started_unix: 0, timed_out: false, cancelled: false,
            left_running: false, stdout: vec![],
        };
        let args = evidence_args(Path::new("t00.mks"), &[3], Path::new("raw.mkv"));
        let failed = |code: i32| copied_whole(&run(code), &args, &out).unwrap_err();
        assert_eq!(failed(234), "ffmpeg exited with code 234");
        assert_eq!(failed(0),
            "it is not known whether ffmpeg read raw.mkv to its end (the record of its errors cannot be read)");
        std::fs::write(with_suffix(&out, ".stderr"), "[error] Error during demuxing: Input/output error\n").unwrap();
        assert_eq!(failed(234), "ffmpeg exited with code 234 (Error during demuxing)");
    }
}
