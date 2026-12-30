//! The ffprobe driver (design parts 5.3, 5.7): the header read (FM-R4) and the streams read of step 9, below normal
//! priority under `limits.header`, step 10's packet listing (below normal priority, under a ceiling) and the argument
//! list of step 10a's proxy check.

use std::io;
use std::path::Path;
use std::time::Duration;

use lazymkv_core::ipc::CANCELLED;
use lazymkv_core::recording::files::{FfprobeStreams, MkvmergeIdent};
use lazymkv_core::recording::header::file_header;

use crate::ffmpeg::ceiling_passed;
use crate::record::{LineAction, ToolCtx};
use crate::run::{code_text, not_read_to_its_end, run_header, run_paused, said_an_error};

/// `["-v","error","-show_streams","-show_format","-of","json",<raw>]` (design part 5.7 step 9). Def: T14. Use: T14,
/// T24.
pub fn probe_args(raw: &Path) -> Vec<String> {
    ["-v", "error", "-show_streams", "-show_format", "-of", "json"]
        .into_iter()
        .map(String::from)
        .chain([raw.display().to_string()])
        .collect()
}

/// `ffprobe` under `limits.header`, below normal priority, recorded into `out`. Exit code 0 parses the standard
/// output; a cancel, the time limit or any other exit code gives the `Err` text (design parts 5.3, 5.7 step 9).
/// Def: T14. Use: T24.
pub fn probe(ctx: &ToolCtx, program: &Path, raw: &Path, out: &Path) -> io::Result<Result<FfprobeStreams, String>> {
    let label = "ffprobe";
    let run = match run_header(ctx, program, &probe_args(raw), out, label)? {
        Ok(run) => run,
        Err(message) => return Ok(Err(message)),
    };
    Ok(match run.exit_code {
        Some(0) => serde_json::from_slice(&run.stdout).map_err(|error| format!("{}: {error}", out.display())),
        code => Err(format!("{label} exited with code {}", code_text(code))),
    })
}

/// `["-v","error","-show_entries","stream:stream_tags:stream_disposition:format:chapter","-of","json",<file>]`: what
/// `recording::header::file_header` reads. It asks for more than Probe does, the chapters, under arguments of its own
/// (FM-R4). Def: FM-3. Use: FM-3, FM-10.
pub fn header_args(file: &Path) -> Vec<String> {
    ["-v", "error", "-show_entries", "stream:stream_tags:stream_disposition:format:chapter", "-of", "json"]
        .into_iter()
        .map(String::from)
        .chain([file.display().to_string()])
        .collect()
}

/// Why `header` gave none, each with its sentence (FM-R27). Def: FM-13. Use: FM-13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderError {
    /// `ffprobe` ended by itself and said what is wrong: it cannot read this file.
    Unreadable(String),
    /// The read did not come to its end, or nobody knows, which says nothing of the file. A cancel is one.
    NotRead(String),
}

impl From<HeaderError> for String {
    fn from(error: HeaderError) -> String {
        match error {
            HeaderError::Unreadable(message) | HeaderError::NotRead(message) => message,
        }
    }
}

/// The header of `file` with `ffprobe`, in the shape the plan and the checks read (FM-R1), under `limits.header`, below
/// normal priority, recorded into `out`. Exit code 0 parses the standard output, unless `not_read_to_its_end` has a
/// sentence: the answer may then lack chapters or tags (FM-R9). It has none for a read error other than EIO, of which
/// `ffprobe` says nothing. A cancel, the time limit or any other exit code gives the `Err` text, as with `probe`.
///
/// `Unreadable` is only a run that ended by itself with another exit code and wrote an error (`said_an_error`). A run
/// that Windows killed ends with 1 too, as one does that cannot read the file, but it says nothing (FM-R27). Def: FM-3.
/// Changed: FM-13. Use: FM-11 to FM-13.
pub fn header(
    ctx: &ToolCtx,
    program: &Path,
    file: &Path,
    out: &Path,
) -> io::Result<Result<MkvmergeIdent, HeaderError>> {
    let label = "ffprobe";
    let run = match run_header(ctx, program, &header_args(file), out, label)? {
        Ok(run) => run,
        Err(message) => return Ok(Err(HeaderError::NotRead(message))),
    };
    Ok(if run.exit_code != Some(0) {
        let message = format!("{label} exited with code {}", code_text(run.exit_code));
        Err(match run.exit_code.is_some() && said_an_error(out) {
            true => HeaderError::Unreadable(message),
            false => HeaderError::NotRead(message),
        })
    } else if let Some(message) = not_read_to_its_end(label, file, out) {
        Err(HeaderError::NotRead(message))
    } else {
        file_header(&run.stdout).map_err(|error| HeaderError::NotRead(format!("{}: {error}", out.display())))
    })
}

/// `["-v","error","-select_streams","s:<stream>","-show_entries","packet=pts_time,duration_time,size","-of","json",
/// <evidence>]`: the packets of subtitle stream `stream` of the evidence file (design part 5.7 step 10). Def: T5-13.
/// Use: T5-14, T5-24.
pub fn packets_args(stream: i64, evidence: &Path) -> Vec<String> {
    ["-v", "error", "-select_streams"]
        .into_iter()
        .map(String::from)
        .chain([format!("s:{stream}")])
        .chain(["-show_entries", "packet=pts_time,duration_time,size", "-of", "json"].into_iter().map(String::from))
        .chain([evidence.display().to_string()])
        .collect()
}

/// The packet listing of `args`, below normal priority, killed once `ceiling` has passed since its start (T35-R11;
/// design part 5.3's 120 s covers only the header calls, `ffprobe -show_streams` among them), recorded into
/// `out`, which is the listing `subs\sub-<n>.packets.json` names, read later by `core::verify::read_packets_file`.
/// Exit code 0 gives `Ok`, unless `not_read_to_its_end` has a sentence for the file, the last of `args`: the listing
/// then holds only a part of the packets, or may (FM-R9). `Ok` does not say that the listing is whole, since `ffprobe`
/// stops without a word at a read error other than EIO: the caller counts the packets (FM-12). A cancel gives
/// `CANCELLED`, the ceiling `ffmpeg::ceiling_passed` (sentence 12), and any other exit code `ffprobe exited with code
/// <c>`, as phase 0's `probe-title.ps1` refuses any exit but 0 (design part 5.7 step 10). Def: T5-13, T35-8, FM-3.
/// Use: T5-14, T5-24.
pub fn packets(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    out: &Path,
    ceiling: Duration,
) -> io::Result<Result<(), String>> {
    let run = run_paused(ctx, program, args, out, Some(ceiling), &mut |_| LineAction::Continue)?;
    Ok(if run.cancelled {
        Err(CANCELLED.to_string())
    } else if run.timed_out {
        Err(ceiling_passed(program, ceiling))
    } else if run.exit_code != Some(0) {
        Err(format!("ffprobe exited with code {}", code_text(run.exit_code)))
    } else {
        let file = args.last().map_or(Path::new(""), Path::new);
        not_read_to_its_end("ffprobe", file, out).map_or(Ok(()), Err)
    })
}

/// Phase 0's proxy check (`scripts/phase0/audio-levels.ps1` line 381) for the audio proxy `proxy`: the stream entries
/// of the file, written as JSON with `-o` to `proxy-check.json`. Both file names are relative: the call runs in the
/// title's work folder through `run_ffmpeg` (design part 5.7 step 10a). Def: T5-13. Use: T5-17.
pub fn proxy_check_args(proxy: &str) -> Vec<String> {
    [
        "-v", "error", "-show_entries",
        "stream=index,codec_type,codec_name,sample_rate,channels,sample_fmt,bits_per_raw_sample:stream_tags",
        "-of", "json", "-o", "proxy-check.json",
    ]
    .into_iter()
    .map(String::from)
    .chain([proxy.to_string()])
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_args_are_v_error_show_streams_show_format_json() {
        assert_eq!(probe_args(std::path::Path::new("raw.mkv")),
            ["-v", "error", "-show_streams", "-show_format", "-of", "json", "raw.mkv"]);
    }

    #[test]
    fn packets_args_select_one_subtitle_stream() {
        assert_eq!(
            packets_args(1, std::path::Path::new("t00.mks")),
            ["-v", "error", "-select_streams", "s:1", "-show_entries", "packet=pts_time,duration_time,size", "-of", "json", "t00.mks"]
        );
    }

    #[test]
    fn proxy_check_args_are_phase_0s_and_write_proxy_check_json() {
        assert_eq!(
            proxy_check_args("audio-proxy.mka.partial"),
            [
                "-v", "error", "-show_entries",
                "stream=index,codec_type,codec_name,sample_rate,channels,sample_fmt,bits_per_raw_sample:stream_tags",
                "-of", "json", "-o", "proxy-check.json", "audio-proxy.mka.partial",
            ]
        );
    }
}
