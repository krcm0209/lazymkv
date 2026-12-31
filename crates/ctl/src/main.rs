//! lazymkvctl's binary (design parts 4.1, 9.5, 9.6). It hands its arguments, context and streams to `lazymkv_ctl::run`.
//! On Windows the engine commands reach the engine through the named pipe's client (design part 3.3); on Linux and
//! macOS there is no transport, and they exit 4 with NO_TRANSPORT (S38). `share-login` stores a share's login in
//! Credential Manager on Windows (OR-3) and exits 4 with NO_VAULT elsewhere. `store-secret` stores any secret there,
//! which the desktop app gives it over a pipe or a person types, and exits 4 elsewhere. `menu-remove` takes agent
//! mode's set-up away on Windows (MR3-R22) and exits 4 elsewhere. `setup` answers the Windows installer and exits 4
//! elsewhere.
fn main() {
    // `setup` runs with raised rights, and a program without them can set this process's variables. So libraries are
    // not looked for by way of PATH, and the folder below which Windows looks for parts of itself, as when `setup` asks
    // for its tasks, comes from Windows. Both before anything else.
    #[cfg(windows)]
    {
        lazymkv_platform::win::keep_libraries_to_known_folders();
        lazymkv_platform::win::set_windows_folder_variables();
    }
    // As lazymkv-dev's main reads them, so a non-Unicode argument cannot panic and the exit codes stay identical (P23).
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let ctx = lazymkv_dev::evidence::Ctx::from_process().with_live_transport();
    #[cfg(windows)]
    let pipe = lazymkv_platform::win::PipeConnector::new(lazymkv_platform::PIPE_NAME);
    #[cfg(windows)]
    let connector: Option<&dyn lazymkv_platform::IpcConnector> = Some(&pipe);
    #[cfg(not(windows))]
    let connector: Option<&dyn lazymkv_platform::IpcConnector> = None;
    let (stdin, stdout, stderr) = (std::io::stdin(), std::io::stdout(), std::io::stderr());
    // `review` and `keep ask` ask their questions only at a terminal (phase 3 design, part 6.3).
    let interactive = std::io::IsTerminal::is_terminal(&stdin);
    // `share-login` stores a share's login in Credential Manager itself, with the password typed while the console's
    // echo is off (OR-3); Linux and macOS have no vault, and it exits 4 there.
    #[cfg(windows)]
    let secrets = lazymkv_platform::win::CredentialStore::new();
    #[cfg(windows)]
    let echo = |on: bool| {
        let _ = lazymkv_platform::win::set_input_echo(on);
    };
    #[cfg(windows)]
    let take_over = |pipe: &str, store: &mut dyn FnMut(&str) -> Result<(), String>| {
        lazymkv_platform::win::take_over(pipe, store)
    };
    #[cfg(windows)]
    let vault = Some(lazymkv_ctl::Vault { secrets: &secrets, echo: &echo, take_over: &take_over });
    #[cfg(not(windows))]
    let vault = None;
    // `menu-remove` asks the machine whether the launcher beside this program can be changed, and starts it with no
    // input, its standard error passed on (MR3-R22).
    #[cfg(windows)]
    let host = lazymkv_platform::win::WinHost::new();
    #[cfg(windows)]
    let writable = |path: &std::path::Path| lazymkv_platform::Host::user_writable(&host, path);
    #[cfg(windows)]
    let start = |program: &std::path::Path, args: &[std::ffi::OsString]| -> std::io::Result<(i32, Vec<u8>)> {
        use std::process::{Command, Stdio};
        let ran = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::inherit()).output()?;
        Ok((ran.status.code().unwrap_or(-1), ran.stdout))
    };
    #[cfg(windows)]
    let removal = Some(lazymkv_ctl::menu_remove::Removal {
        raised: lazymkv_platform::process_is_raised(),
        exe_dir: std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)),
        local: std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from),
        writable: &writable,
        run: &start,
    });
    #[cfg(not(windows))]
    let removal = None;
    // `setup` asks this PC, and the engine over connections of its own.
    #[cfg(windows)]
    let this_pc = lazymkv_platform::win::ThisPc::new();
    #[cfg(windows)]
    let setup = Some(lazymkv_ctl::setup::SetupNeeds {
        pc: &this_pc,
        connector: std::sync::Arc::new(lazymkv_platform::win::PipeConnector::new(lazymkv_platform::PIPE_NAME)),
    });
    #[cfg(not(windows))]
    let setup = None;
    let code = lazymkv_ctl::run_with(&argv, lazymkv_ctl::Env { ctx: &ctx, connector, stdin: &mut stdin.lock(),
        out: &mut stdout.lock(), err: &mut stderr.lock(), interactive }, lazymkv_ctl::Parts { vault, removal, setup });
    std::process::exit(code);
}
