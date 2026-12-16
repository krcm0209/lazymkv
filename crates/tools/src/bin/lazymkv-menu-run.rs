//! `lazymkv-menu-run`, the runner (the engine step, Task 6): the engine starts it with the user's ordinary rights to
//! make one job's menu map with the user's own agent program (SC-1, SC-2).
//!
//! `lazymkv-menu-run job PLANFILE` reads the plan file, starts a thread that looks for the job folder's stop file
//! twice a second and cancels the job when it is there, and runs the job through `job::run_job_here`, printing its
//! lines. It exits 0 when the job's end record was written, 2 otherwise (a plan file that does not read included).
//! `lazymkv-menu-run rights OUT` writes one line to the file OUT and exits 0: `raised=<yes|no>`, followed on Windows
//! by ` session=<n>`. Anything else is a usage error (exit 2).

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use lazymkv_platform::{process_is_raised, process_session};
use lazymkv_tools::menu_agent::job::{read_plan, run_job_here, STOP_FILE};
use lazymkv_tools::CancelToken;

/// The usage line.
const USAGE: &str = "usage: lazymkv-menu-run job PLANFILE | lazymkv-menu-run rights OUT";
/// How often the stop file is looked for.
const STOP_EVERY: Duration = Duration::from_millis(500);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    match args.as_slice() {
        [verb, plan] if verb == "job" => job(Path::new(plan)),
        [verb, out] if verb == "rights" => rights(Path::new(out)),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// `job PLANFILE`.
fn job(plan_file: &Path) -> ExitCode {
    let plan = match read_plan(plan_file) {
        Ok(plan) => plan,
        Err(reason) => {
            eprintln!("lazymkv-menu-run: {reason}");
            return ExitCode::from(2);
        }
    };
    let cancel = CancelToken::default();
    let stop = plan.job_dir.join(STOP_FILE);
    let raise = cancel.clone();
    // The thread ends with the process.
    std::thread::spawn(move || {
        while fs::symlink_metadata(&stop).is_err() {
            std::thread::sleep(STOP_EVERY);
        }
        raise.cancel();
    });
    // A line that cannot be printed is dropped: the end record is what the engine reads.
    let mut print = |line: &str| {
        let _ = writeln!(std::io::stdout(), "{line}");
    };
    let written = run_job_here(&plan, cancel, process_is_raised(), &mut print);
    ExitCode::from(if written { 0 } else { 2 })
}

/// `rights OUT`.
fn rights(out: &Path) -> ExitCode {
    let mut line = format!("raised={}", if process_is_raised() { "yes" } else { "no" });
    if cfg!(windows) {
        let session = process_session().map_or_else(|| "unknown".to_string(), |session| session.to_string());
        line.push_str(&format!(" session={session}"));
    }
    match fs::write(out, format!("{line}\n")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => {
            eprintln!("lazymkv-menu-run: the file cannot be written");
            ExitCode::from(2)
        }
    }
}
