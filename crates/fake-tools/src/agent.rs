//! `fake-agent`, the stand-in for a user's agent program (agent mode step 5, Task 3). It is started as
//! `fake-agent PLAN BRIEF [WORK]` and plays the made-up plan in the JSON file `PLAN`: it writes files, starts commands,
//! prints what happened and writes `answer.json` last. A made-up `fault` makes one thing different. It uses the
//! standard library and `serde_json` only. Only the fault `child` starts a process: a copy of itself that sleeps with
//! the same output streams, then writes a file.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, ExitCode, Output, Stdio};
use std::time::Duration;

use serde::Deserialize;

/// The exit code for a call that is not in the stand-in's form (and for a fault it does not know).
const EXIT_REFUSED: u8 = 64;
/// The exit code for a brief that cannot be read.
const EXIT_NO_BRIEF: u8 = 9;
/// The hidden mode of the `child` fault's copy: `--sleeper FILE SECONDS`.
const SLEEPER: &str = "--sleeper";
/// The faults the plan may name.
const FAULTS: [&str; 7] = ["hang", "no-answer", "loud", "child", "env", "plant", "late-answer"];
/// How many times a busy command is started in all, and the pause between two starts.
const BUSY_TRIES: u32 = 20;
const BUSY_PAUSE: Duration = Duration::from_millis(50);

/// The made-up plan; every key may be absent.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Plan {
    /// Files to write below the current folder: path to content.
    files: BTreeMap<String, String>,
    /// Commands to start, each its program (as given) and arguments.
    commands: Vec<Vec<String>>,
    /// The answer as JSON.
    answer: Option<serde_json::Value>,
    /// The answer as it is.
    answer_text: Option<String>,
    /// The exit code.
    exit: u8,
    /// The one thing that is different.
    fault: Option<String>,
    /// For `loud`: how many MiB of lines to write.
    loud_mib: usize,
    /// For `child`: the file the sleeping copy writes.
    late_file: String,
    /// For `child` and `late-answer`: how long to sleep.
    late_seconds: u64,
    /// For `plant`: the name of the file to write, and its content.
    plant_name: String,
    plant_text: String,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [mode, file, seconds] = args.as_slice() {
        if mode == SLEEPER {
            return sleeper(file, seconds);
        }
    }
    if args.len() < 2 || args.len() > 3 {
        return ExitCode::from(EXIT_REFUSED);
    }
    let Some(plan) = fs::read_to_string(&args[0]).ok().and_then(|text| serde_json::from_str::<Plan>(&text).ok()) else {
        return ExitCode::from(EXIT_REFUSED);
    };
    if plan.fault.as_deref().is_some_and(|fault| !FAULTS.contains(&fault)) {
        return ExitCode::from(EXIT_REFUSED);
    }
    play(&plan, &args[1], args.get(2).map(String::as_str)).unwrap_or(ExitCode::from(EXIT_REFUSED))
}

/// The copy of the `child` fault: sleeps, then writes its file.
fn sleeper(file: &str, seconds: &str) -> ExitCode {
    let Ok(seconds) = seconds.parse::<u64>() else {
        return ExitCode::from(EXIT_REFUSED);
    };
    std::thread::sleep(Duration::from_secs(seconds));
    match fs::write(file, "late\n") {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(EXIT_REFUSED),
    }
}

/// Plays the plan, in the order of the form; an error is a stream or a file that cannot be written.
fn play(plan: &Plan, brief: &str, work: Option<&str>) -> io::Result<ExitCode> {
    let mut out = io::stdout().lock();
    let fault = plan.fault.as_deref();
    writeln!(out, "agent cwd={}", std::env::current_dir()?.display())?;
    if let Some(work) = work {
        writeln!(out, "agent work={work}")?;
    }
    if fs::File::open(brief).is_err() || !Path::new(brief).is_file() {
        writeln!(out, "brief missing")?;
        out.flush()?;
        return Ok(ExitCode::from(EXIT_NO_BRIEF));
    }
    out.flush()?;
    match fault {
        Some("hang") => loop {
            std::thread::sleep(Duration::from_secs(3600));
        },
        Some("loud") => {
            let line = format!("{}\n", "x".repeat(1023));
            for _ in 0..plan.loud_mib.saturating_mul(1024) {
                out.write_all(line.as_bytes())?;
            }
            out.flush()?;
        }
        Some("child") => {
            let mut child = Command::new(std::env::current_exe()?);
            child
                .arg(SLEEPER)
                .arg(&plan.late_file)
                .arg(plan.late_seconds.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::inherit())
                .stderr(Stdio::inherit());
            child.spawn()?;
        }
        Some("env") => {
            let mut names: Vec<String> = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned()).collect();
            names.sort();
            for name in names {
                writeln!(out, "ENV {name}")?;
            }
            let first = std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).next());
            let mut valued: Vec<String> = std::env::vars_os()
                .filter(|(name, _)| name.to_string_lossy().starts_with("AGENT_"))
                .map(|(name, value)| format!("{}={}", name.to_string_lossy(), value.to_string_lossy()))
                .collect();
            valued.sort();
            for pair in valued {
                writeln!(out, "{pair}")?;
            }
            writeln!(out, "PATH0 {}", first.map(|entry| entry.display().to_string()).unwrap_or_default())?;
            out.flush()?;
        }
        _ => {}
    }
    for (name, content) in &plan.files {
        write_file(Path::new(name), content)?;
    }
    if fault == Some("plant") {
        fs::write(&plan.plant_name, &plan.plant_text)?;
    }
    for (index, command) in plan.commands.iter().enumerate() {
        let number = index + 1;
        let ran = match command.split_first() {
            Some((program, rest)) => run_command(program, rest),
            None => Err(io::ErrorKind::InvalidInput.into()),
        };
        match ran {
            Ok(output) => {
                out.write_all(&output.stdout)?;
                out.write_all(&output.stderr)?;
                match output.status.code() {
                    Some(code) => writeln!(out, "CMD {number} exit={code}")?,
                    None => writeln!(out, "CMD {number} exit=none")?,
                }
            }
            Err(error) => writeln!(out, "CMD {number} exit=none error={}", error.kind())?,
        }
        out.flush()?;
    }
    if fault != Some("no-answer") {
        match (&plan.answer, &plan.answer_text) {
            (_, Some(text)) => fs::write("answer.json", text)?,
            (Some(answer), None) => fs::write("answer.json", answer.to_string())?,
            (None, None) => {}
        }
    }
    if fault == Some("late-answer") {
        std::thread::sleep(Duration::from_secs(plan.late_seconds));
    }
    Ok(ExitCode::from(plan.exit))
}

/// Runs a command of the plan to its end and keeps its output. A start that is refused as busy is tried again, as the
/// engine's `testkit::retry_busy` does, which this program cannot use. The bound `lazymkv-menu` is a copy made some
/// milliseconds ago by the test's process, and on Linux it cannot be started while a program that another test starts
/// at that moment still holds the copy's write handle.
fn run_command(program: &str, args: &[String]) -> io::Result<Output> {
    let mut tries = 1;
    loop {
        match Command::new(program).args(args).stdin(Stdio::null()).output() {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy && tries < BUSY_TRIES => {
                tries += 1;
                std::thread::sleep(BUSY_PAUSE);
            }
            ran => return ran,
        }
    }
}

/// Writes one file of the plan, making the folders below it.
fn write_file(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}
