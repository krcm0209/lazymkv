//! The ffmpeg driver (design parts 5.3, 5.7 step 10a; R5-code-27): the argument lists of step 10a's two passes and the one runner every FFmpeg-suite call of step 10a goes through, below normal priority under `ProcessGuard`, recorded capture-style (design part 7.2), in the title's work folder when given one (T5-R37, T5-R39).

use std::io;
use std::path::Path;
use std::time::Duration;

use lazymkv_core::ipc::CANCELLED;
use lazymkv_platform::{seconds_text, Spawn};

use crate::record::{run_recorded_in, LineAction, Limits, RunResult, ToolCtx};
use crate::run::code_text;

/// The ceiling of each run of step 10a, and of step 10's subtitle copy and packet listings, for a title of
/// `title_seconds`: the longer of `limits.exit_wait` and the title's own running time, so a pass slower than the film
/// plays is taken as stuck (T35-R11, T35-E13). A title without a running time gives 0, so the exit wait. Def: T35-8.
/// Use: T35-8.
pub fn pass_ceiling(limits: &Limits, title_seconds: u64) -> Duration {
    limits.exit_wait.max(Duration::from_secs(title_seconds))
}

/// Sentence 12, `<program> did not finish within <n> s and was killed`: `<program>` is the program's file stem and
/// `<n>` the ceiling in the form of sentence 17 (T35-R11). `run_ffmpeg` and `ffprobe::packets` give it for a run killed
/// at its ceiling. Def: T35-8. Use: T35-8.
pub fn ceiling_passed(program: &Path, ceiling: Duration) -> String {
    format!("{} did not finish within {} s and was killed", stem(program), seconds_text(ceiling))
}

/// `program`'s file name without its extension, or "" when it has none.
fn stem(program: &Path) -> String {
    program.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `["-hide_banner","-layouts"]`: ffmpeg's table of channel layouts, which phase 0's `audio-levels.ps1` read (line 122)
/// before it named a layout in a filter (design part 5.7 step 10a). Def: T5-13. Use: T5-17, T5-24.
pub fn layouts_args() -> Vec<String> {
    ["-hide_banner", "-layouts"].into_iter().map(String::from).collect()
}

/// `["-i",<raw>,"-map","0:a","-c","copy","-f","streamhash","-hash","md5",<out>]`: the setting-off pass of design part
/// 5.7 step 10a word for word (R6-phase0-54): every audio stream copied, hashed with MD5 and written to `out`.
/// Def: T5-13. Use: T5-17, T5-24.
pub fn streamhash_args(raw: &Path, out: &str) -> Vec<String> {
    ["-i"]
        .into_iter()
        .map(String::from)
        .chain([raw.display().to_string()])
        .chain(["-map", "0:a", "-c", "copy", "-f", "streamhash", "-hash", "md5"].into_iter().map(String::from))
        .chain([out.to_string()])
        .collect()
}

/// A checksum of each of `tracks`, the IDs of a rip's tracks, in that order, on standard output. By name and not
/// `-map 0`, since FFmpeg lists an attachment as a stream too. `core::audio::pass::track_hashes` reads it.
pub fn track_hash_args(raw: &Path, tracks: &[i64]) -> Vec<String> {
    let mut args = vec!["-i".to_string(), raw.display().to_string()];
    for track in tracks {
        args.extend(["-map".to_string(), format!("0:{track}")]);
    }
    args.extend(["-c", "copy", "-f", "streamhash", "-hash", "md5", "-"].map(String::from));
    args
}

/// The file in the run's work folder that a long pass writes its progress to.
pub const PROGRESS_FILE: &str = "progress.txt";

/// `["-progress","progress.txt","-stats_period","5"]`: ffmpeg writes how far it is to `PROGRESS_FILE` in its working
/// folder every five seconds. Goes before a pass's own arguments.
pub fn progress_args() -> Vec<String> {
    ["-progress", PROGRESS_FILE, "-stats_period", "5"].into_iter().map(String::from).collect()
}

/// How far a pass over `seconds` of film is, from 0 to 1, by the text of its progress file: the last whole line with
/// a time, or 1 once ffmpeg has written its end. A line without a line end is still being written and does not count.
/// None while the file says nothing, or when `seconds` is 0.
pub fn progress_fraction(text: &str, seconds: u64) -> Option<f64> {
    if seconds == 0 {
        return None;
    }
    let mut done = None;
    for line in text.split_inclusive('\n').filter_map(|line| line.strip_suffix('\n')).map(str::trim_end) {
        if line == "progress=end" {
            return Some(1.0);
        }
        if let Some(micros) = line.strip_prefix("out_time_us=").and_then(|value| value.parse::<u64>().ok()) {
            done = Some(micros);
        }
    }
    done.map(|micros| (micros as f64 / (seconds as f64 * 1e6)).min(1.0))
}

/// Runs `program`, any program of the FFmpeg suite, with `args` below normal priority (R1-evidence-5: the tool
/// lookup's program under `ProcessGuard`, design part 5.3), killed once `ceiling` has passed since its start
/// (T35-R11), with no extra environment variable and `cwd` as its working folder when given, recorded into `out` as
/// design part 7.2 records a tool (`<out>`, `.stderr`, `.timing.jsonl`, `.exit.json`). A kill, a cancel or an error of
/// the recorder pauses `limits.after_kill` before the return (S56). Exit code 0 gives the run, whose `stdout` the
/// caller reads (`-layouts` needs it); a cancel gives `CANCELLED`, the ceiling `ceiling_passed` (sentence 12), and any
/// other end `<program stem> exited with code <c>` (`none` for a run without an exit code).
/// Task 17 runs step 10a's ffmpeg passes, `-layouts` and its ffprobe proxy check through it. Def: T5-13, T35-8.
/// Use: T5-17.
pub fn run_ffmpeg(
    ctx: &ToolCtx,
    program: &Path,
    args: &[String],
    out: &Path,
    cwd: Option<&Path>,
    ceiling: Duration,
) -> io::Result<Result<RunResult, String>> {
    let spawn = Spawn {
        program: program.to_path_buf(),
        args: args.to_vec(),
        env: Vec::new(),
        below_normal: true,
        cwd: cwd.map(Path::to_path_buf),
        memory_limit: None,
        bare_env: false,
    };
    let ran = run_recorded_in(ctx, &spawn, out, Some(ceiling), &mut |_| LineAction::Continue);
    if ran.as_ref().map_or(true, |run| run.timed_out || run.cancelled) {
        std::thread::sleep(ctx.limits.after_kill);
    }
    let run = ran?;
    Ok(if run.cancelled {
        Err(CANCELLED.to_string())
    } else if run.timed_out {
        Err(ceiling_passed(program, ceiling))
    } else if run.exit_code == Some(0) {
        Ok(run)
    } else {
        Err(format!("{} exited with code {}", stem(program), code_text(run.exit_code)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn layouts_args_are_hide_banner_and_layouts() {
        assert_eq!(layouts_args(), ["-hide_banner", "-layouts"]);
    }

    #[test]
    fn streamhash_args_copy_every_audio_stream() {
        assert_eq!(
            streamhash_args(Path::new("raw.mkv"), "streamhash.txt"),
            ["-i", "raw.mkv", "-map", "0:a", "-c", "copy", "-f", "streamhash", "-hash", "md5", "streamhash.txt"]
        );
    }

    #[test]
    fn track_hash_args_name_each_track_and_write_to_standard_output() {
        assert_eq!(
            track_hash_args(Path::new("raw.mkv"), &[0, 2]),
            ["-i", "raw.mkv", "-map", "0:0", "-map", "0:2", "-c", "copy", "-f", "streamhash", "-hash", "md5", "-"]
        );
    }

    fn limits(exit_wait: Duration) -> Limits {
        Limits { header: Duration::from_secs(120), scan: Duration::from_secs(60), exit_wait,
            after_kill: Duration::from_secs(10), kill_wait: Duration::from_secs(90), stall: Duration::from_secs(300),
            no_line: Duration::from_secs(300), read_error_rate: 20, read_errors: Duration::from_secs(900) }
    }

    #[test]
    fn the_ceiling_is_the_longer_of_the_exit_wait_and_the_title() {
        let half_hour = limits(Duration::from_secs(1800));
        assert_eq!(pass_ceiling(&half_hour, 7000), Duration::from_secs(7000));
        assert_eq!(pass_ceiling(&half_hour, 600), Duration::from_secs(1800));
        assert_eq!(pass_ceiling(&half_hour, 0), Duration::from_secs(1800), "a title without a running time");
        assert_eq!(pass_ceiling(&limits(Duration::from_secs(60)), 60), Duration::from_secs(60));
    }

    #[test]
    fn the_ceiling_sentence_names_the_programs_stem_and_the_seconds() {
        let program = Path::new("tools").join(format!("ffprobe{}", std::env::consts::EXE_SUFFIX));
        let sentence = "ffprobe did not finish within 1 s and was killed";
        assert_eq!(ceiling_passed(&program, Duration::from_secs(1)), sentence);
        assert_eq!(ceiling_passed(Path::new("ffmpeg"), Duration::from_millis(300)),
            "ffmpeg did not finish within 0.3 s and was killed");
    }

    /// The file and not a pipe, as decided in KP5-R10, when lazymkv's own ffmpeg was built with the `file` protocol
    /// alone. Since `track_copy` it has `pipe` too (`packaging/ffmpeg/build.sh`), and this pass keeps its file.
    #[test]
    fn progress_goes_to_a_file_and_never_to_a_pipe() {
        assert_eq!(progress_args(), ["-progress", "progress.txt", "-stats_period", "5"]);
    }

    #[test]
    fn the_last_whole_line_counts() {
        let text = "out_time_us=25000000\nprogress=continue\nout_time_us=50000000\n";
        assert_eq!(progress_fraction(text, 100), Some(0.5));
        assert_eq!(progress_fraction(&format!("{text}out_time_us=9900"), 100), Some(0.5), "a line still being written");
        assert_eq!(progress_fraction(&format!("{text}out_time_us=N/A\n"), 100), Some(0.5), "a line without a time");
    }

    /// CR and LF at the end of a line read as LF alone.
    #[test]
    fn a_line_may_end_with_cr_and_lf() {
        for text in [
            "out_time_us=25000000\nprogress=continue\nout_time_us=50000000\n",
            "out_time_us=25000000\nprogress=continue\nout_time_us=50000000\nout_time_us=99",
            "out_time_us=N/A\nprogress=continue\n",
            "out_time_us=99000000\nprogress=end\n",
        ] {
            assert_eq!(progress_fraction(&text.replace('\n', "\r\n"), 100), progress_fraction(text, 100), "{text}");
        }
    }

    #[test]
    fn the_end_is_the_end() {
        assert_eq!(progress_fraction("out_time_us=99000000\nprogress=end\n", 100), Some(1.0));
        assert_eq!(progress_fraction("out_time_us=200000000\n", 100), Some(1.0));
    }

    #[test]
    fn nothing_is_said_without_a_length() {
        assert_eq!(progress_fraction("out_time_us=25000000\nprogress=end\n", 0), None);
        assert_eq!(progress_fraction("", 100), None);
        assert_eq!(progress_fraction("out_time_us=-5\n", 100), None);
    }
}
