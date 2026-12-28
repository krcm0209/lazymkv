//! lazymkv, the desktop app. What it does is in the library beside this file, where the tests reach it.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    // First of all, while no other thread runs.
    lazymkv_platform::win::prepare_process();
    // An argument that is no proper text is not one the app knows, and the box that says so shows it as well as it can.
    lazymkv_ui::start(std::env::args_os().skip(1).map(|argument| argument.to_string_lossy().into_owned()))
}

#[cfg(not(windows))]
fn main() {
    println!("{}", lazymkv_app_model::words::ONLY_WINDOWS);
}
