//! `lazymkv-menu-run`, the runner (the engine step, Task 6): the engine starts it with the user's ordinary rights to
//! make one job's menu map with the user's own agent program (SC-1, SC-2). The program is `job::run_program` (ruling
//! PD-6), told whether this process has raised rights as the operating system answers it.

use std::process::ExitCode;

use lazymkv_platform::process_is_raised;
use lazymkv_tools::menu_agent::job::run_program;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    ExitCode::from(run_program(&args, process_is_raised()))
}
