//! A role's process (agent mode step 5, Task 4): `launch_recorded` starts a copy of the stand-in agent `fake-agent`
//! through the platform's process guard, writes its two output streams to new files up to a bound, and ends it at
//! its time stop or a cancel. Every plan here is made up.

mod common;

use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lazymkv_core::testsupport::Scratch;
use lazymkv_platform::{native_guard, Spawn};
use lazymkv_tools::menu_run::launch::{launch_recorded, Recorded, Stopped};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
const MIB: u64 = 1024 * 1024;

/// A scratch folder with a copy of `fake-agent`, a made-up brief, a work folder and the two output files' paths.
struct Agent {
    scratch: Scratch,
    program: PathBuf,
    work: PathBuf,
    out: PathBuf,
    err: PathBuf,
}

impl Agent {
    fn new(tag: &str) -> Agent {
        let scratch = Scratch::new(tag);
        let program = scratch.0.join(format!("fake-agent{EXE}"));
        common::copy_settled(env!("CARGO_BIN_EXE_fake-agent"), &program);
        let work = scratch.0.join("work");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join("BRIEF.md"), "a made-up brief\n").unwrap();
        let (out, err) = (scratch.0.join("agent-out.txt"), scratch.0.join("agent-err.txt"));
        Agent { scratch, program, work, out, err }
    }

    /// The agent started as `fake-agent PLAN BRIEF WORK` in its work folder, with `plan` as its plan.
    fn spawn(&self, plan: &serde_json::Value) -> Spawn {
        let plan_file = self.scratch.0.join("plan.json");
        fs::write(&plan_file, plan.to_string()).unwrap();
        let args = [plan_file, self.work.join("BRIEF.md"), self.work.clone()];
        Spawn {
            program: self.program.clone(),
            args: args.iter().map(|path| path.to_str().unwrap().to_string()).collect(),
            env: Vec::new(),
            below_normal: false,
            cwd: Some(self.work.clone()),
            memory_limit: None,
            bare_env: false,
        }
    }

    fn run(&self, plan: serde_json::Value, cap: Duration, max_bytes: u64) -> io::Result<Recorded> {
        launch_recorded(&*native_guard(), &self.spawn(&plan), cap, &|| false, &self.out, &self.err, max_bytes)
    }
}

#[test]
fn the_output_goes_to_the_two_files_and_the_exit_is_kept() {
    let agent = Agent::new("agent-process-exit");
    let plan = serde_json::json!({ "answer_text": "made up", "exit": 7 });
    let recorded = agent.run(plan, Duration::from_secs(60), MIB).unwrap();
    assert_eq!(recorded.exit, Some(7));
    assert_eq!(recorded.stopped, Stopped::No);
    assert!(!recorded.cut && !recorded.streams_open, "{recorded:?}");
    assert!(recorded.seconds >= 0.0 && recorded.seconds < 30.0, "{recorded:?}");
    let out = fs::read_to_string(&agent.out).unwrap();
    assert!(out.starts_with("agent cwd="), "{out}");
    assert!(out.contains("agent work="), "{out}");
    assert_eq!(fs::read(&agent.err).unwrap(), b"");
    assert_eq!(fs::read_to_string(agent.work.join("answer.json")).unwrap(), "made up");
}

#[test]
fn output_past_the_bound_is_dropped_and_marked() {
    let agent = Agent::new("agent-process-loud");
    let plan = serde_json::json!({ "fault": "loud", "loud_mib": 3 });
    let recorded = agent.run(plan, Duration::from_secs(60), MIB).unwrap();
    // The agent wrote all of its 3 MiB and ended by itself: the rest was read and dropped.
    assert_eq!((recorded.exit, recorded.stopped), (Some(0), Stopped::No));
    assert!(recorded.cut);
    assert_eq!(fs::metadata(&agent.out).unwrap().len(), 1_048_576);
    assert!(fs::read_to_string(&agent.out).unwrap().starts_with("agent cwd="));
    // A stream under the bound is not cut.
    let quiet = Agent::new("agent-process-quiet");
    let recorded = quiet.run(serde_json::json!({}), Duration::from_secs(60), MIB).unwrap();
    assert!(!recorded.cut);
}

#[test]
fn the_time_stop_ends_the_agent_and_says_so() {
    let agent = Agent::new("agent-process-time");
    let started = Instant::now();
    let recorded = agent.run(serde_json::json!({ "fault": "hang" }), Duration::from_secs(1), MIB).unwrap();
    assert_eq!(recorded.stopped, Stopped::Time);
    assert!(recorded.seconds >= 1.0 && recorded.seconds < 6.0, "{recorded:?}");
    assert!(started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    // A killed process has no exit code on Unix; a Job Object's kill gives one on Windows.
    if cfg!(unix) {
        assert_eq!(recorded.exit, None);
    }
    assert!(fs::read_to_string(&agent.out).unwrap().starts_with("agent cwd="));
}

#[test]
fn a_cancel_ends_the_agent_and_says_so() {
    let agent = Agent::new("agent-process-cancel");
    let out = agent.out.clone();
    // The cancel comes once the agent has written its first line.
    let cancel = move || fs::read(&out).is_ok_and(|text| text.ends_with(b"\n"));
    let spawn = agent.spawn(&serde_json::json!({ "fault": "hang" }));
    let started = Instant::now();
    let recorded =
        launch_recorded(&*native_guard(), &spawn, Duration::from_secs(120), &cancel, &agent.out, &agent.err, MIB);
    let recorded = recorded.unwrap();
    assert_eq!(recorded.stopped, Stopped::Cancel);
    assert!(started.elapsed() < Duration::from_secs(30), "far below the cap of 120 s");
    assert!(!recorded.streams_open, "{recorded:?}");
}

#[test]
fn an_existing_output_file_starts_nothing() {
    let agent = Agent::new("agent-process-exists");
    let plan = serde_json::json!({ "files": { "first.txt": "made up" }, "answer_text": "x" });
    fs::write(&agent.out, "kept").unwrap();
    let refused = agent.run(plan.clone(), Duration::from_secs(60), MIB).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
    assert!(!agent.work.join("first.txt").exists(), "the agent was started");
    assert_eq!(fs::read_to_string(&agent.out).unwrap(), "kept");
    assert!(!agent.err.exists());

    // The same when only the error file exists; the output file made for the run is taken away again.
    fs::remove_file(&agent.out).unwrap();
    fs::write(&agent.err, "kept").unwrap();
    let refused = agent.run(plan, Duration::from_secs(60), MIB).unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::AlreadyExists);
    assert!(!agent.work.join("first.txt").exists(), "the agent was started");
    assert!(!agent.out.exists());
    assert_eq!(fs::read_to_string(&agent.err).unwrap(), "kept");
}

#[test]
fn a_program_that_does_not_exist_is_an_error() {
    let agent = Agent::new("agent-process-missing");
    let program = agent.scratch.0.join(format!("no-such-agent{EXE}"));
    let spawn = Spawn { program, ..agent.spawn(&serde_json::json!({})) };
    let cap = Duration::from_secs(60);
    let result = launch_recorded(&*native_guard(), &spawn, cap, &|| false, &agent.out, &agent.err, MIB);
    assert!(result.is_err(), "{result:?}");
}

#[cfg(windows)]
#[test]
fn the_time_stop_ends_the_agents_children_too() {
    let agent = Agent::new("agent-process-tree");
    // The agent starts a child that writes `late.txt` after 3 s, then waits on a second copy that sleeps 30 s; the
    // time stop at 1 s must end all three.
    let program = agent.program.to_str().unwrap().to_string();
    let plan = serde_json::json!({
        "fault": "child",
        "late_file": "late.txt",
        "late_seconds": 3,
        "commands": [[program, "--sleeper", "later.txt", "30"]],
    });
    let started = Instant::now();
    let recorded = agent.run(plan, Duration::from_secs(1), MIB).unwrap();
    assert_eq!(recorded.stopped, Stopped::Time);
    assert!(recorded.seconds < 6.0, "{recorded:?}");
    let six = started + Duration::from_secs(6);
    if let Some(left) = six.checked_duration_since(Instant::now()) {
        std::thread::sleep(left);
    }
    assert!(!agent.work.join("late.txt").exists(), "the agent's child outlived the time stop");
    assert!(!agent.work.join("later.txt").exists());
}

#[cfg(unix)]
#[test]
fn a_child_that_outlives_the_agent_is_reported() {
    let agent = Agent::new("agent-process-orphan");
    // The agent ends at once; its child keeps the output streams for 5 s, then writes `late.txt`.
    let plan = serde_json::json!({ "fault": "child", "late_file": "late.txt", "late_seconds": 5 });
    let started = Instant::now();
    let recorded = agent.run(plan, Duration::from_secs(60), MIB).unwrap();
    let took = started.elapsed();
    assert_eq!((recorded.exit, recorded.stopped), (Some(0), Stopped::No));
    assert!(recorded.streams_open, "{recorded:?}");
    assert!(took < Duration::from_millis(4500), "the child held the return: {took:?}");
    // The child is waited for here, so that no process of this test is left behind.
    let deadline = started + Duration::from_secs(20);
    while !agent.work.join("late.txt").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(agent.work.join("late.txt").exists(), "the child never wrote its file");
}
