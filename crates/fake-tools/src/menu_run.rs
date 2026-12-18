//! `fake-menu-run`, the stand-in for the runner `lazymkv-menu-run` (the engine step, Task 9; ruling PD-6). It is the
//! runner's whole program, `job::run_program`, told that the process does not have raised rights: a test machine may
//! run its tests raised (CI's Windows machine does), and there the runner would refuse every job. The shipped program
//! always asks the operating system. The verb `rights` asks it here too.

use std::process::ExitCode;

use lazymkv_tools::menu_agent::job::run_program;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    ExitCode::from(run_program(&args, false))
}
