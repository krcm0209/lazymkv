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

/// The word of the one protection a test build leaves out (MR2-R12); `None` in the real build. A test build is the same
/// program compiled with `--cfg lazymkv_menu_launch_leaves_out="WORD"`, so a proof can show the launcher's own checks
/// catch the gap. This is the only definition that is chosen by the setting; everything else asks it at run time.
#[cfg(lazymkv_menu_launch_leaves_out = "container")]
pub const LEFT_OUT: Option<&str> = Some("container");
#[cfg(lazymkv_menu_launch_leaves_out = "job")]
pub const LEFT_OUT: Option<&str> = Some("job");
#[cfg(lazymkv_menu_launch_leaves_out = "handles")]
pub const LEFT_OUT: Option<&str> = Some("handles");
#[cfg(lazymkv_menu_launch_leaves_out = "lpac")]
pub const LEFT_OUT: Option<&str> = Some("lpac");
#[cfg(lazymkv_menu_launch_leaves_out = "station")]
pub const LEFT_OUT: Option<&str> = Some("station");
#[cfg(lazymkv_menu_launch_leaves_out = "mitigations")]
pub const LEFT_OUT: Option<&str> = Some("mitigations");
#[cfg(not(any(
    lazymkv_menu_launch_leaves_out = "container",
    lazymkv_menu_launch_leaves_out = "job",
    lazymkv_menu_launch_leaves_out = "handles",
    lazymkv_menu_launch_leaves_out = "lpac",
    lazymkv_menu_launch_leaves_out = "station",
    lazymkv_menu_launch_leaves_out = "mitigations",
)))]
pub const LEFT_OUT: Option<&str> = None;

/// The start of the file name a test build must have to run (MR2-R12).
#[cfg(any(windows, test))]
const TEST_BUILD_NAME: &str = "lazymkv-menu-launch-no-";

/// True when a program with file name `name` may run as a test build: the name starts with `lazymkv-menu-launch-no-`,
/// whatever the case of its ASCII letters.
#[cfg(any(windows, test))]
fn may_run_as(name: &str) -> bool {
    let n = TEST_BUILD_NAME.len();
    name.len() >= n && name.as_bytes()[..n].eq_ignore_ascii_case(TEST_BUILD_NAME.as_bytes())
}

/// True when this program's own file name (not its path) allows a test build to run; false when it cannot be read.
#[cfg(windows)]
fn own_name_may_run() -> bool {
    std::env::current_exe().ok().and_then(|p| p.file_name().and_then(|n| n.to_str()).map(may_run_as)).unwrap_or(false)
}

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
        (format!("{NOT_WINDOWS}{}\n", line::left_out_tail(LEFT_OUT)), line::EXIT_SETUP)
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

/// A set-up's or removal's line with a test build's tail before its newline (the real build's line is left as it is).
#[cfg(windows)]
fn tagged((text, code): (String, i32)) -> (String, i32) {
    (format!("{}{}\n", text.trim_end_matches('\n'), line::left_out_tail(LEFT_OUT)), code)
}

/// The order of a run's first step: system libraries from Windows' folder only, then the command line's form.
#[cfg(windows)]
fn windows_main(args: &[std::ffi::OsString]) -> (String, i32) {
    if let Some(word) = LEFT_OUT {
        // A test build never makes the profile or holds a process through its weakened start (MR2-E12), whatever its
        // name; and any other form runs only under a test build's own name (MR2-R12).
        let first = args.first().and_then(|a| a.to_str());
        if first == Some("--setup") || first == Some("--teardown") {
            let form = if first == Some("--setup") { "setup" } else { "teardown" };
            return (format!("SBRUN {form} failed call=test_build error=0 left_out={word}\n"), line::EXIT_SETUP);
        }
        if !own_name_may_run() {
            return said(&launch::stopped(line::Stop::Setup(line::Failure { call: "test_build", error: 0 })));
        }
    }
    // Before the form is known: a run-shaped line whatever the form (the set-up's and removal's readers take any line
    // that is not theirs as a failure).
    if let Err(f) = win::sys::system_dlls_only() {
        return said(&launch::stopped(line::Stop::Setup(f)));
    }
    match args::parse(args) {
        Err(refusal) if refusal.setup => tagged(setup::usage(args.first().and_then(|a| a.to_str()), refusal)),
        Err(refusal) => said(&launch::stopped(line::Stop::Refused(refusal.reason))),
        Ok(args::Command::Setup { work }) => tagged(setup::setup(&work)),
        Ok(args::Command::Teardown { work }) => tagged(setup::teardown(&work)),
        Ok(args::Command::Run(req)) => said(&launch::run(&req)),
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn a_name_may_run_when_it_starts_with_the_test_builds_prefix_whatever_the_case() {
        assert!(may_run_as("lazymkv-menu-launch-no-job.exe"));
        assert!(may_run_as("LAZYMKV-Menu-Launch-NO-container.EXE"));
        assert!(may_run_as("lazymkv-menu-launch-no-"));
    }

    #[test]
    fn the_real_name_cargos_name_and_short_or_other_names_may_not_run() {
        for name in [
            "lazymkv-menu-launch.exe",
            "lazymkv-menu-launch-abc123.exe",
            "lazymkv-menu-launch-no",
            "xlazymkv-menu-launch-no-job.exe",
            "lazymkv-menu-launch-n\u{f6}-job",
            "",
            "lazymkv",
        ] {
            assert!(!may_run_as(name), "{name:?}");
        }
    }

    #[test]
    fn the_normal_build_leaves_nothing_out() {
        #[cfg(not(any(
            lazymkv_menu_launch_leaves_out = "container",
            lazymkv_menu_launch_leaves_out = "job",
            lazymkv_menu_launch_leaves_out = "handles",
            lazymkv_menu_launch_leaves_out = "lpac",
            lazymkv_menu_launch_leaves_out = "station",
            lazymkv_menu_launch_leaves_out = "mitigations",
        )))]
        assert_eq!(LEFT_OUT, None);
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
