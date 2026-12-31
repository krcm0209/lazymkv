//! The stand-in agent (agent mode step 5, Task 3): it plays a plan file, so that tests of the agent's start need no
//! real agent program. It is copied into a scratch folder before it is started, as a program file is busy while it
//! runs on Windows and a program started from the build folder would find the built `lazymkv-menu` beside itself.

mod common;

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

/// A scratch folder with a copy of `fake-agent` in it, a brief and a plan.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    fn new() -> Scratch {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir()
            .join(format!("lazymkv-fake-agent-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::SeqCst)));
        fs::create_dir_all(root.join("work")).unwrap();
        common::copy_settled(env!("CARGO_BIN_EXE_fake-agent"), &root.join(format!("fake-agent{EXE}")));
        fs::write(root.join("brief.md"), "a made-up brief\n").unwrap();
        Scratch { root }
    }

    fn agent(&self) -> Command {
        Command::new(self.root.join(format!("fake-agent{EXE}")))
    }

    fn plan(&self, json: &str) -> PathBuf {
        let plan = self.root.join("plan.json");
        fs::write(&plan, json).unwrap();
        plan
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn run(&self, json: &str) -> Output {
        let plan = self.plan(json);
        self.agent()
            .arg(plan)
            .arg(self.root.join("brief.md"))
            .arg(self.work())
            .current_dir(self.work())
            .output()
            .unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn it_writes_its_files_runs_its_commands_and_answers_last() {
    let scratch = Scratch::new();
    let status = env!("CARGO_BIN_EXE_fake-menu-command");
    let plan = serde_json::json!({
        "files": { "scripts/s01.txt": "key ENTER\nstate\n" },
        "commands": [[status, "status"], ["no-such-program-lazymkv"]],
        "answer": { "form": "lazymkv menu agent answer v1" },
        "exit": 3
    });
    let output = scratch.run(&plan.to_string());
    let out = text(&output);
    assert_eq!(output.status.code(), Some(3), "{out}");
    let work = scratch.work();
    assert!(out.starts_with("agent cwd="), "{out}");
    assert!(out.contains(&format!("agent work={}", work.display())), "{out}");
    assert_eq!(fs::read_to_string(work.join("scripts/s01.txt")).unwrap(), "key ENTER\nstate\n");
    // The stand-in command stands beside no state in the build folder, so it refuses; its refusal comes before the
    // line that ends it, and a program that cannot be started is `exit=none` with the kind of its error.
    let first = out.find("lazymkv-menu: not bound to a job").expect("the command's own output");
    let cmd1 = out.find("CMD 1 exit=64").expect("CMD 1");
    assert!(first < cmd1, "{out}");
    assert!(out.contains(&format!("CMD 2 exit=none error={}\n", ErrorKind::NotFound)), "{out}");
    let answer: serde_json::Value = serde_json::from_str(&fs::read_to_string(work.join("answer.json")).unwrap()).unwrap();
    assert_eq!(answer["form"], "lazymkv menu agent answer v1");

    // `answer_text` is written as it is.
    let output = scratch.run(r#"{ "answer_text": "not json at all" }"#);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(fs::read_to_string(work.join("answer.json")).unwrap(), "not json at all");

    // Neither means no file; the fault `no-answer` also writes none.
    fs::remove_file(work.join("answer.json")).unwrap();
    assert_eq!(scratch.run("{}").status.code(), Some(0));
    assert!(!work.join("answer.json").exists());
    scratch.run(r#"{ "answer_text": "x", "fault": "no-answer" }"#);
    assert!(!work.join("answer.json").exists());

    // The fault `plant` writes its file before the commands.
    scratch.run(r#"{ "fault": "plant", "plant_name": "planted.cmd", "plant_text": "echo made up\n" }"#);
    assert_eq!(fs::read_to_string(work.join("planted.cmd")).unwrap(), "echo made up\n");

    // The fault `late-answer` writes the answer, then sleeps, then exits.
    let started = Instant::now();
    let output = scratch.run(r#"{ "answer_text": "late", "fault": "late-answer", "late_seconds": 1 }"#);
    assert_eq!(output.status.code(), Some(0));
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!(fs::read_to_string(work.join("answer.json")).unwrap(), "late");
}

#[test]
fn it_exits_9_without_a_brief_and_64_without_its_arguments() {
    let scratch = Scratch::new();
    let plan = scratch.plan(r#"{ "answer_text": "x" }"#);
    let output = scratch.agent().arg(&plan).arg(scratch.root.join("absent.md")).current_dir(scratch.work()).output().unwrap();
    assert_eq!(output.status.code(), Some(9));
    assert!(text(&output).contains("brief missing"), "{}", text(&output));
    assert!(!scratch.work().join("answer.json").exists());

    assert_eq!(scratch.agent().output().unwrap().status.code(), Some(64));
    assert_eq!(scratch.agent().arg(&plan).output().unwrap().status.code(), Some(64));
    let brief = scratch.root.join("brief.md");
    let extra = scratch.agent().arg(&plan).arg(&brief).arg("w").arg("extra").output().unwrap();
    assert_eq!(extra.status.code(), Some(64));
    // A fault word it does not know is 64 too.
    assert_eq!(scratch.run(r#"{ "fault": "made-up-word" }"#).status.code(), Some(64));
}

#[test]
fn the_env_fault_prints_names_only() {
    let scratch = Scratch::new();
    let plan = scratch.plan(r#"{ "fault": "env" }"#);
    let output = scratch
        .agent()
        .arg(plan)
        .arg(scratch.root.join("brief.md"))
        .current_dir(scratch.work())
        .env("LAZYMKV_FAKE_AGENT_SAMPLE", "a-made-up-value-that-must-not-print")
        .output()
        .unwrap();
    let out = text(&output);
    assert!(out.lines().any(|l| l == "ENV LAZYMKV_FAKE_AGENT_SAMPLE"), "{out}");
    assert!(!out.contains("a-made-up-value-that-must-not-print"), "{out}");
    assert!(out.lines().any(|l| l.starts_with("PATH0 ")), "{out}");
    let names: Vec<&str> = out.lines().filter_map(|l| l.strip_prefix("ENV ")).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
}

#[test]
fn the_child_fault_writes_the_late_file_when_nothing_ends_it() {
    let scratch = Scratch::new();
    let work = scratch.work();
    let plan = scratch.plan(r#"{ "fault": "child", "late_file": "late.txt", "late_seconds": 1 }"#);
    let started = Instant::now();
    // The agent's output goes to a file, so that the sleeper's copy of the stream does not hold this test.
    let log = fs::File::create(scratch.root.join("out.txt")).unwrap();
    let status = scratch
        .agent()
        .arg(plan)
        .arg(scratch.root.join("brief.md"))
        .current_dir(&work)
        .stdout(log)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(0));
    assert!(!work.join("late.txt").exists() || started.elapsed() >= Duration::from_secs(1));
    let deadline = Instant::now() + Duration::from_secs(20);
    while !work.join("late.txt").exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(work.join("late.txt").exists(), "the child never wrote its file");
}

#[test]
fn the_stand_in_command_says_it_is_not_bound_when_no_state_stands_beside_it() {
    let scratch = Scratch::new();
    let copy = scratch.root.join(format!("fake-menu-command{EXE}"));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-menu-command"), &copy);
    let output = Command::new(&copy).arg("status").current_dir(scratch.work()).output().unwrap();
    assert_eq!(output.status.code(), Some(64));
    let all = format!("{}{}", text(&output), String::from_utf8_lossy(&output.stderr));
    assert!(all.lines().any(|l| l == "lazymkv-menu: not bound to a job"), "{all}");
}

/// Linux refuses to start a program while any process holds its file open for writing, as another test's fork does for
/// a moment with a fresh copy. The stand-in starts such a command again, and says so when it stays refused.
#[cfg(target_os = "linux")]
#[test]
fn a_busy_command_is_started_again_until_its_tries_are_used_up() {
    let scratch = Scratch::new();
    let program = scratch.root.join("fake-menu-command");
    common::copy_settled(env!("CARGO_BIN_EXE_fake-menu-command"), &program);
    let plan = serde_json::json!({ "commands": [[program, "status"]] }).to_string();
    let held = fs::OpenOptions::new().write(true).open(&program).unwrap();
    let out = text(&scratch.run(&plan));
    assert!(out.contains(&format!("CMD 1 exit=none error={}\n", ErrorKind::ExecutableFileBusy)), "{out}");
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
    });
    let out = text(&scratch.run(&plan));
    release.join().unwrap();
    assert!(out.contains("CMD 1 exit=64\n"), "{out}");
}
