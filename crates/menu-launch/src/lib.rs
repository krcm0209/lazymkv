#![deny(unsafe_code)]

#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

// Plain Rust, tested on every system. Only the Windows build calls `args` and `env`; the stub build that prints
// `not_windows` uses one exit code of `line`, whose other items are gated the same way.
#[cfg(any(windows, test))]
pub(crate) mod args;
#[cfg(any(windows, test))]
pub(crate) mod env;
pub(crate) mod line;

#[cfg(windows)]
mod launch;
#[cfg(windows)]
mod setup;

#[cfg(not(windows))]
const NOT_WINDOWS: &str = "SBRUN rc=70 cause=setup call=not_windows error=0 seconds=0.0 peak_mb=0 left=0";

/// The whole program: `args` without the program's own name, `out` the standard output, the result the exit code.
/// Exactly one line is written to `out`, last, and nothing to standard error.
pub fn run(args: Vec<std::ffi::OsString>, out: &mut dyn std::io::Write) -> i32 {
    #[cfg(windows)]
    let (text, code) = guarded(|| windows_main(&args));
    #[cfg(not(windows))]
    let (text, code) = {
        let _ = args;
        (format!("{NOT_WINDOWS}\n"), line::EXIT_SETUP)
    };
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
    code
}

/// Runs `f` with a panic hook that writes nothing; a panic becomes the launcher's own failure line (MR2-E13). The
/// hook in place before is put back.
#[cfg(windows)]
fn guarded(f: impl FnOnce() -> (String, i32)) -> (String, i32) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::panic::set_hook(before);
    result.unwrap_or_else(|_| said(&launch::stopped(line::Stop::Setup(line::Failure { call: "panic", error: 0 }))))
}

/// The result line of `o` and its exit code.
#[cfg(windows)]
fn said(o: &line::Outcome) -> (String, i32) {
    let mut v = Vec::new();
    // Writing to memory cannot fail.
    let _ = line::write(&mut v, o);
    (String::from_utf8_lossy(&v).into_owned(), o.rc as i32)
}

/// The order of a run's first step: system libraries from Windows' folder only, then the command line's form.
#[cfg(windows)]
fn windows_main(args: &[std::ffi::OsString]) -> (String, i32) {
    // Before the form is known: a run-shaped line whatever the form (the set-up's and removal's readers take any line
    // that is not theirs as a failure).
    if let Err(f) = win::sys::system_dlls_only() {
        return said(&launch::stopped(line::Stop::Setup(f)));
    }
    match args::parse(args) {
        Err(refusal) if refusal.setup => setup::usage(args.first().and_then(|a| a.to_str()), refusal),
        Err(refusal) => said(&launch::stopped(line::Stop::Refused(refusal.reason))),
        Ok(args::Command::Setup { work }) => setup::setup(&work),
        Ok(args::Command::Teardown { work }) => setup::teardown(&work),
        Ok(args::Command::Run(req)) => said(&launch::run(&req)),
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn the_stub_says_it_is_not_windows() {
        let mut out = Vec::new();
        assert_eq!(run(Vec::new(), &mut out), 70);
        assert_eq!(String::from_utf8(out).unwrap(), format!("{NOT_WINDOWS}\n"));
    }
}
