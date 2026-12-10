//! `lazymkv-menu`, the agent's one command (agent mode step 4, ST-8): the arguments, the state file that stands beside
//! this program (T5-2; no environment variable and no argument names one), the system's process guard and the real
//! output streams, handed to `command::main_with`.

use std::process::ExitCode;

use lazymkv_platform::native_guard;
use lazymkv_tools::menu_run::command::{main_with, state_beside};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    let program = std::env::current_exe().ok();
    let state = program.as_deref().and_then(state_beside).filter(|state| state.exists());
    let guard = native_guard();
    let code = main_with(&args, state.as_deref(), &*guard, &mut std::io::stdout(), &mut std::io::stderr());
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
