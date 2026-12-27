//! The set-up of a runtime of the second form (agent mode's menu runtime, step 3, MR3-R11): the launcher makes the
//! container profile its sessions run in. The runner asks for it once a job, before the first session; asking again is
//! safe. Only one answer means that it worked, and every other one is a failure. No text holds a path.

use std::path::Path;
use std::time::{Duration, Instant};

use lazymkv_platform::{ProcessGuard, Spawn};

use super::launch::{launch, word_of};
use super::session::paused;
use super::BUSY_TRIES;

/// What the launcher gets for a set-up before it is ended.
const SETUP_TIME: Duration = Duration::from_secs(60);
/// What the launcher's own lines start with.
const LINE_START: &[u8] = b"SBRUN ";

/// How the set-up ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupEnd {
    /// The profile is there.
    Ok,
    /// Another launch of the same user went on, at every try.
    Busy,
    /// The launcher named the call that failed and its error.
    Failed { call: String, error: String },
    /// Anything else, and a launcher that could not be started or was ended.
    NoAnswer,
}

/// The answer's reading alone: `Ok` only for exit 0 and a last `SBRUN` line that begins `SBRUN setup ok ` and holds no
/// `left_out=`, which only a test build prints. A failure is read from the set-up's own line, and from a run's line
/// (`SBRUN rc=`), which the launcher prints when it fails before it knows what it was asked for.
pub fn setup_answer(exit: Option<i32>, stdout: &[u8]) -> SetupEnd {
    let line = stdout.split(|byte| *byte == b'\n').rev().find(|line| line.starts_with(LINE_START));
    let Some(text) = line.and_then(|line| std::str::from_utf8(line).ok()) else { return SetupEnd::NoAnswer };
    let text = text.trim_end_matches('\r');
    if text.starts_with("SBRUN setup ok ") {
        let ok = exit == Some(0) && !text.contains("left_out=");
        return if ok { SetupEnd::Ok } else { SetupEnd::NoAnswer };
    }
    let failed = text.strip_prefix("SBRUN setup failed ").or_else(|| text.strip_prefix("SBRUN rc="));
    let Some(words) = failed else { return SetupEnd::NoAnswer };
    let word = |key: &str| words.split(' ').find_map(|field| field.strip_prefix(key)).and_then(word_of);
    match (word("call="), word("error=")) {
        (Some(call), _) if call == "busy" => SetupEnd::Busy,
        (Some(call), Some(error)) => SetupEnd::Failed { call, error },
        _ => SetupEnd::NoAnswer,
    }
}

/// Runs `LAUNCHER --setup --work WORK` and reads its answer; each try is ended after 60 seconds. A busy launcher is
/// tried again as a session's is: `BUSY_TRIES` launches at most, `busy_pause` apart, and no new one once that many
/// pauses have passed since the first. `cancel` ends a launch and a pause.
pub fn ask_setup(
    launcher: &Path,
    work: &Path,
    guard: &dyn ProcessGuard,
    cancel: &dyn Fn() -> bool,
    busy_pause: Duration,
) -> SetupEnd {
    let Some(work_text) = work.to_str() else { return SetupEnd::NoAnswer };
    let spawn = Spawn {
        program: launcher.to_path_buf(),
        args: ["--setup", "--work", work_text].map(String::from).to_vec(),
        env: Vec::new(),
        below_normal: false,
        cwd: Some(work.to_path_buf()),
        memory_limit: None,
        bare_env: true,
    };
    let first = Instant::now();
    let mut tries = 1;
    loop {
        let Ok(launched) = launch(guard, &spawn, SETUP_TIME, cancel) else { return SetupEnd::NoAnswer };
        let end = setup_answer(launched.exit.filter(|_| !launched.killed), &launched.stdout);
        // The next try would come past the limit: the wait for it would be for nothing.
        let late = first.elapsed() + busy_pause >= busy_pause * BUSY_TRIES;
        if end != SetupEnd::Busy || tries >= BUSY_TRIES || late || !paused(busy_pause, cancel) {
            return end;
        }
        tries += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_but_ok_is_a_failure() {
        const OK: &str = "SBRUN setup ok profile=1 removed_folder=0 removed_key=0 sid=S-1-15-2-1-2-3-4-5-6-7";
        let answer = |exit: i32, text: &str| setup_answer(Some(exit), format!("{text}\r\n").as_bytes());
        let failed = |call: &str, error: &str| SetupEnd::Failed { call: call.to_string(), error: error.to_string() };
        assert_eq!(answer(0, "SBRUN setup done"), SetupEnd::NoAnswer);
        assert_eq!(setup_answer(Some(0), b""), SetupEnd::NoAnswer);
        assert_eq!(
            answer(70, "SBRUN setup failed call=CreateAppContainerProfile error=5"),
            failed("CreateAppContainerProfile", "5")
        );
        assert_eq!(answer(0, &format!("{OK} left_out=token")), SetupEnd::NoAnswer);
        assert_eq!(answer(70, OK), SetupEnd::NoAnswer);
        assert_eq!(answer(70, "SBRUN setup failed call=busy error=32"), SetupEnd::Busy);
        assert_eq!(
            answer(70, "SBRUN setup failed call=test_build error=0 left_out=token"),
            failed("test_build", "0")
        );
        assert_eq!(answer(0, OK), SetupEnd::Ok);
        // The launcher's failure before it knows the form is a line of a run.
        let run = "SBRUN rc=70 cause=setup call=SetDefaultDllDirectories error=87 seconds=0.0 peak_mb=0 left=0";
        assert_eq!(answer(70, run), failed("SetDefaultDllDirectories", "87"));
        // One without both words says nothing of what failed.
        assert_eq!(answer(70, "SBRUN rc=70 cause=setup call=panic seconds=0.0"), SetupEnd::NoAnswer);
        assert_eq!(answer(64, "SBRUN rc=64 cause=refused reason=ascii seconds=0.0"), SetupEnd::NoAnswer);
        // The last `SBRUN` line counts, and a call that was ended has no exit.
        assert_eq!(answer(0, &format!("{OK}\nSBRUN setup done")), SetupEnd::NoAnswer);
        assert_eq!(setup_answer(None, OK.as_bytes()), SetupEnd::NoAnswer);
    }
}
