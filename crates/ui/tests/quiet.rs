//! What the installer gets from `lazymkv.exe` when it makes or removes the tasks with `--quiet`: the reason through a
//! pipe, though the program is one with a window, and never a box, which would wait for a click for ever.
//!
//! Not with the feature `demo`: the trial program has only the app's task, whose program is there, and would make it.
#![cfg(all(windows, not(feature = "demo")))]

use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use lazymkv_app_model::words;

/// How long a run may take before it is ended.
const LIMIT: Duration = Duration::from_secs(60);

/// How the program ended, and what it wrote.
struct Ran {
    code: Option<i32>,
    /// Its standard output.
    said: String,
    /// Its standard error.
    errors: String,
}

/// Runs the program with `arguments` to its end.
fn run(arguments: &[&str]) -> Ran {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lazymkv"))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the program starts");
    let start = Instant::now();
    // It writes far less than a pipe holds, so nobody has to read meanwhile.
    while child.try_wait().expect("the state of the program").is_none() {
        if start.elapsed() > LIMIT {
            // An error here means that it ended by itself in this moment.
            let _ = child.kill();
            let _ = child.wait();
            panic!("{arguments:?}: no end after {} seconds, as with a box that nobody closes", LIMIT.as_secs());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let output = child.wait_with_output().expect("what the program wrote");
    let text = |bytes| String::from_utf8(bytes).expect("UTF-8");
    Ran { code: output.status.code(), said: text(output.stdout), errors: text(output.stderr) }
}

/// TS-R9 and TS-R10. The folder of a build holds no engine, so the installation stops before it changes anything.
#[test]
fn a_quiet_refusal_is_written_and_shows_no_box() {
    let ran = run(&["--install-tasks", "--quiet"]);
    assert_eq!((ran.code, ran.errors.as_str()), (Some(1), ""));
    assert!(ran.said.starts_with(words::TASKS_NOT_MADE), "{}", ran.said);
    assert!(ran.said.contains("lazymkv-engine.exe is not there"), "{}", ran.said);

    // Never with `--remove-tasks`, which would remove the tasks of this PC if the unknown word were let through.
    let unknown = run(&["--install-tasks", "--quiet", "--nonsense"]);
    assert_eq!(unknown.code, Some(2));
    assert!(unknown.said.contains("--nonsense"), "{}", unknown.said);
    // One line end after the sentence, and nothing else.
    assert!(unknown.said.ends_with(".\n"), "{:?}", unknown.said);
}
