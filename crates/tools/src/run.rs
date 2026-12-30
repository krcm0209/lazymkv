//! The ways of running a tool that the drivers of mkvmerge, ffprobe and ffmpeg share (design part 5.3): below normal
//! priority and recorded, with the pause of S56 after a kill; under a time limit, or for as long as the work moves on.
//! And what a finished run's errors say of a read that stopped early (FM-R9).

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use lazymkv_core::ipc::CANCELLED;
use lazymkv_platform::{seconds_text, Spawn};

use crate::record::{
    ms_since, run_kept, run_recorded, run_watched, with_suffix, Keep, LineAction, RunResult, ToolCtx,
};

/// `exit_code` as text, or `none` when the process ended without one.
pub(crate) fn code_text(exit_code: Option<i32>) -> String {
    exit_code.map_or_else(|| "none".to_string(), |code| code.to_string())
}

/// `run_recorded` below normal priority, then the pause of S56 after any kill. It pauses too when the recorder gives
/// `Err`, because the recorder kills the tool on its error paths without saying so.
pub(crate) fn run_paused(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    out: &Path,
    limit: Option<Duration>,
    on_line: &mut dyn FnMut(&str) -> LineAction,
) -> io::Result<RunResult> {
    pause_after_kill(ctx, run_recorded(ctx, program, args, out, limit, true, on_line))
}

/// `ran` as it is, after the pause that `run_paused` describes.
fn pause_after_kill(ctx: &ToolCtx, ran: io::Result<RunResult>) -> io::Result<RunResult> {
    if ran.as_ref().map_or(true, |run| run.timed_out || run.cancelled) {
        std::thread::sleep(ctx.limits.after_kill);
    }
    ran
}

/// A header call of `label` under `limits.header` (design part 5.3): the finished run, or the `Err` text when the
/// owner cancelled it or it passed the limit and was killed. Def: T14. Use: T14.
pub(crate) fn run_header(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    out: &Path,
    label: &str,
) -> io::Result<Result<RunResult, String>> {
    let run = run_paused(ctx, program, args, out, Some(ctx.limits.header), &mut |_| LineAction::Continue)?;
    Ok(if run.cancelled {
        Err(CANCELLED.to_string())
    } else if run.timed_out {
        Err(format!("{label} did not finish within {} s and was killed", seconds_text(ctx.limits.header)))
    } else {
        Ok(run)
    })
}

/// How a run of `run_while_moving` ended. Def: FM-3. Use: FM-3, FM-4, FM-5.
#[derive(Clone, Debug)]
pub enum Moving {
    /// The tool ended by itself, with any exit code.
    Ended(RunResult),
    /// It was killed because nothing had moved for `limits.no_line`.
    Stalled,
    /// It was killed because `ctx.cancel` was raised.
    Cancelled,
}

/// Runs `program` below normal priority with no time limit, recorded into `out` as `keep` says. `moved` is asked of
/// each line of standard output whether the work moved on; the run is killed once `limits.no_line` has passed since
/// the start or the last line that did (T35-R10, T35-E5; FM-R13). Of that and a cancel, the first to come names the
/// kill. After a kill, or an error of the recorder, it pauses `limits.after_kill` (S56). Def: FM-3. Use: FM-3, FM-4,
/// FM-5.
pub fn run_while_moving(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    out: &Path,
    keep: Keep,
    moved: &mut dyn FnMut(&str) -> bool,
) -> io::Result<Moving> {
    let stalled = AtomicBool::new(false);
    // Taken before the spawn; the last line that moved in milliseconds since then.
    let started = Instant::now();
    let last_moved = AtomicU64::new(0);
    let (cancel, no_line) = (ctx.cancel.clone(), ctx.limits.no_line);
    let (stalled_ref, moved_ref) = (&stalled, &last_moved);
    let verdict = move |_: &AtomicBool| {
        if cancel.is_cancelled() {
            return true;
        }
        let last = Duration::from_millis(moved_ref.load(Ordering::SeqCst));
        if started.elapsed().saturating_sub(last) < no_line {
            return false;
        }
        stalled_ref.store(true, Ordering::SeqCst);
        true
    };
    let spawn = Spawn { program: program.to_path_buf(), args: args.to_vec(), below_normal: true, ..Spawn::default() };
    let run = run_watched(ctx, verdict, |inner_ctx| {
        let ran = run_kept(inner_ctx, &spawn, out, keep, None, &mut |line| {
            // The time it came, not the time `moved` took to look at it.
            let arrived = ms_since(started);
            if moved(line) {
                last_moved.store(arrived, Ordering::SeqCst);
            }
            LineAction::Continue
        });
        pause_after_kill(inner_ctx, ran)
    })?;
    Ok(if run.cancelled && stalled.load(Ordering::SeqCst) {
        Moving::Stalled
    } else if run.cancelled {
        Moving::Cancelled
    } else {
        Moving::Ended(run)
    })
}

/// What FFmpeg's programs write of a read that stopped before the end of a file (FM-R9).
const CUT_SHORT: [&str; 3] = ["Read error", "Error during demuxing", "File ended prematurely"];

/// What `cut_short` gives when the errors of the run are not there to be read.
const NO_RECORD: &str = "the record of its errors cannot be read";

/// The level marks of FFmpeg's programs, all that `-loglevel` knows.
const LEVELS: [&str; 9] = ["quiet", "panic", "fatal", "error", "warning", "info", "verbose", "debug", "trace"];

/// A line that a program of FFmpeg's wrote to standard error, as its level mark and the text behind it:
/// `[in#0/matroska,webm @ 0x77] [error] Read error` is `error` and `Read error`. The parts that wrote the line come
/// first, each with its address, which has no `0x` on Windows. Only a mark right behind them is one, so a mark within
/// a track's name is text. A program run without `level+` marks no line: None, and the text behind the parts.
/// Def: FM-3. Use: FM-3, FM-4, FM-5, FM-7.
pub fn mark_and_text(line: &str) -> (Option<&str>, &str) {
    let mut text = line;
    while let Some((bracket, rest)) = text.strip_prefix('[').and_then(|text| text.split_once("] ")) {
        if LEVELS.contains(&bracket) {
            return (Some(bracket), rest);
        }
        if !bracket.contains(" @ ") {
            break;
        }
        text = rest;
    }
    (None, text)
}

/// What `<out>.stderr` says of a read that stopped early, the first of `CUT_SHORT` in it; None when it holds none of
/// them (FM-R9). `ffprobe` and `ffmpeg` end with exit code 0 after such a read. `ffmpeg` writes one of the texts for
/// every read error; `ffprobe` writes `Read error` for one kind only, EIO, and stops without a word for every other. So
/// None for a run of `ffprobe` does not say that the file was read whole: its listing has to be counted too.
///
/// Only errors are searched (`cut_short_in`). An `<out>.stderr` that is missing or cannot be read gives `NO_RECORD`,
/// never None. Def: FM-3. Use: FM-3.
pub fn cut_short(out: &Path) -> Option<&'static str> {
    first_said(out, cut_short_in).unwrap_or(Some(NO_RECORD))
}

/// The text of `CUT_SHORT` in one line of errors. Only an error counts: a line marked `[error]`, `[fatal]` or
/// `[panic]`, or one without a mark, as `ffprobe -v error` writes them. At `level+verbose` FFmpeg also prints the names
/// of tracks and chapters, marked `[info]`. Def: FM-4. Use: FM-3, FM-4.
pub(crate) fn cut_short_in(line: &str) -> Option<&'static str> {
    let text = error_in(line)?;
    CUT_SHORT.into_iter().find(|seen| text.contains(seen))
}

/// The text of a line of errors that is marked `[error]`, `[fatal]` or `[panic]`, or not marked; None for any other.
fn error_in(line: &str) -> Option<&str> {
    let (mark, text) = mark_and_text(line);
    matches!(mark, None | Some("error" | "fatal" | "panic")).then_some(text)
}

/// What `ffmpeg` says of a place in the rip that it cannot read. It goes on behind it and ends with exit code 0
/// (FM-R16), so for `cut_short` it is none of the texts. Def: FM-13. Use: FM-13.
pub const HOLE: &str = "invalid as first byte of an EBML number";

/// Whether `ffmpeg` met a hole in the rip, by the text of a copy's `<out>.stderr`. Only an error counts, as in
/// `cut_short_in`: the name of a track stands in a line marked `[info]` there. Def: FM-13. Use: FM-13.
pub fn met_a_hole(stderr: &str) -> bool {
    stderr.lines().filter_map(error_in).any(|text| text.contains(HOLE))
}

/// Whether `<out>.stderr` holds an error with any text. A record that is missing or cannot be read holds none that is
/// known. Def: FM-13. Use: FM-13.
pub(crate) fn said_an_error(out: &Path) -> bool {
    let error = |line: &str| error_in(line).filter(|text| !text.trim().is_empty()).map(|_| "an error");
    first_said(out, error).is_ok_and(|said| said.is_some())
}

/// What `said_in` gives for the first line of `<out>.stderr` for which it gives anything; None when it gives nothing
/// for any line. `Err` when the record is missing or cannot be read, which says nothing of what it held. Def: FM-4.
/// Use: FM-3, FM-4, FM-13.
pub(crate) fn first_said(
    out: &Path,
    said_in: impl Fn(&str) -> Option<&'static str>,
) -> io::Result<Option<&'static str>> {
    let mut errors = BufReader::new(File::open(with_suffix(out, ".stderr"))?);
    let mut line = Vec::new();
    while errors.read_until(b'\n', &mut line)? > 0 {
        if let Some(said) = said_in(&String::from_utf8_lossy(&line)) {
            return Ok(Some(said));
        }
        line.clear();
    }
    Ok(None)
}

/// The sentence for a run of `program` that ended with exit code 0 and of which `cut_short` says something:
/// `<program> could not read <file name> to its end (<text>)`, and for `NO_RECORD`, where that is not known, `it is not
/// known whether <program> read <file name> to its end (<text>)`. None when `cut_short` gives None, which for `ffprobe`
/// does not say that `file` was read whole. Def: FM-3. Use: FM-3, FM-4, FM-5.
pub(crate) fn not_read_to_its_end(program: &str, file: &Path, out: &Path) -> Option<String> {
    let text = cut_short(out)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    Some(if text == NO_RECORD {
        format!("it is not known whether {program} read {name} to its end ({text})")
    } else {
        format!("{program} could not read {name} to its end ({text})")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::temp_dir;

    #[test]
    fn a_line_is_split_into_its_mark_and_its_text() {
        for (line, mark, text) in [
            ("[info]   Metadata:", Some("info"), "  Metadata:"),
            ("[in#0/matroska,webm @ 0x7715014000] [error] Read error", Some("error"), "Read error"),
            ("[in#0/matroska,webm @ 0000020c3f0a5b40] [warning] odd", Some("warning"), "odd"),
            ("[vist#0:0/h264 @ 0x7715014000] [dec:h264 @ 0x7715014a00] [fatal] odd", Some("fatal"), "odd"),
            ("[info]     title           : [error] odd", Some("info"), "    title           : [error] odd"),
            ("[verbose] [error] odd", Some("verbose"), "[error] odd"),
            // Without `level+` no line has a mark; what stands in the text is not one.
            ("[matroska,webm @ 0x77c3038000] Read error", None, "Read error"),
            ("Read error", None, "Read error"),
            ("odd [error] odd", None, "odd [error] odd"),
            ("[made up] [error] odd", None, "[made up] [error] odd"),
            ("[verbose] ", Some("verbose"), ""),
            ("[", None, "["),
            ("", None, ""),
        ] {
            assert_eq!(mark_and_text(line), (mark, text), "{line}");
        }
    }

    /// A missing record is told apart from one in which no line says anything.
    #[test]
    fn the_first_line_that_says_something_is_found() {
        let out = temp_dir("first-said").join("copy.txt");
        let rule = |line: &str| ["one", "two"].into_iter().find(|said| line.contains(said));
        assert_eq!(first_said(&out, rule).unwrap_err().kind(), io::ErrorKind::NotFound);
        for (record, said) in [
            (&b""[..], None),
            (b"other\r\nlines\r\n", None),
            (b"other\nline two\nline one\n", Some("two")),
            // Not UTF-8, and no line break at the end.
            (b"\xff\xfe\nline \xff one", Some("one")),
        ] {
            std::fs::write(with_suffix(&out, ".stderr"), record).unwrap();
            assert_eq!(first_said(&out, rule).unwrap(), said, "{}", String::from_utf8_lossy(record));
        }
    }

    /// A hole is told of by an error, whichever its level. A track may have the same text for its name.
    #[test]
    fn a_hole_is_an_error_with_its_text() {
        let line = |mark: &str| format!("[matroska,webm @ 0x1] {mark}0x00 at pos 9 (0x9) {HOLE}\n");
        for (mark, hole) in [("[error] ", true), ("[fatal] ", true), ("[panic] ", true), ("", true),
            ("[warning] ", false), ("[info] ", false), ("[verbose] ", false)] {
            assert_eq!(met_a_hole(&format!("[verbose] odd\n{}[verbose] odd\n", line(mark))), hole, "{mark}");
        }
        assert!(!met_a_hole("") && !met_a_hole("[error] Read error\n"));
        assert_eq!(cut_short_in(&line("[error] ")), None, "the read went on behind it");
    }

    #[test]
    fn the_sentence_says_no_more_than_is_known() {
        let out = temp_dir("not-read").join("copy.txt");
        let sentence = || not_read_to_its_end("ffprobe", &Path::new("staging").join("film.mkv"), &out);
        let unknown = "it is not known whether ffprobe read film.mkv to its end (the record of its errors cannot be \
            read)";
        assert_eq!(sentence().as_deref(), Some(unknown));
        std::fs::write(with_suffix(&out, ".stderr"), "[matroska,webm @ 0x77c3038000] Read error\n").unwrap();
        assert_eq!(sentence().as_deref(), Some("ffprobe could not read film.mkv to its end (Read error)"));
        std::fs::write(with_suffix(&out, ".stderr"), "").unwrap();
        assert_eq!(sentence(), None);
    }
}
