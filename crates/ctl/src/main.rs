//! lazymkvctl's binary (design parts 4.1, 9.5, 9.6). It hands its arguments, context and streams to `lazymkv_ctl::run`.
//! On Windows the engine commands reach the engine through the named pipe's client (design part 3.3); on Linux and
//! macOS there is no transport, and they exit 4 with NO_TRANSPORT (S38). `share-login` stores a share's login in
//! Credential Manager on Windows (OR-3) and exits 4 with NO_VAULT elsewhere.
fn main() {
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
    // `review` asks its questions only at a terminal (phase 3 design, part 6.3).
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
    let vault = Some(lazymkv_ctl::Vault { secrets: &secrets, echo: &echo });
    #[cfg(not(windows))]
    let vault = None;
    let code = lazymkv_ctl::run_with_vault(&argv, lazymkv_ctl::Env { ctx: &ctx, connector, stdin: &mut stdin.lock(),
        out: &mut stdout.lock(), err: &mut stderr.lock(), interactive }, vault);
    std::process::exit(code);
}
