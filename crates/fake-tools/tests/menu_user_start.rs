//! `lazymkv-dev menu user-start PROGRAM [ARG...]` (the engine step's task 8): starts a program through
//! `native_user_starter()` (elsewhere than Windows, a plain start) and prints `started` and `exit CODE`. The program
//! is the stand-in `fake-agent`, which ends with the exit code its made-up plan names. Nothing here names a real disc.
//! On Windows the start is the desktop start, which CI's machine refuses (no desktop of a user, or a raised one): there
//! the verb either works as elsewhere or exits 2 with one of the start's refusals, as `lazymkv-platform`'s own Windows
//! test accepts them.

mod common;

use std::fs;

use lazymkv_core::testsupport::Scratch;
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::UserStartError;

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

fn user_start(scratch: &Scratch, more: &[&str]) -> (i32, String, String) {
    let mut argv: Vec<String> = ["menu", "user-start"].map(String::from).to_vec();
    argv.extend(more.iter().map(|word| word.to_string()));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&Ctx::for_test(&scratch.0), &argv, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

#[test]
fn menu_user_start_runs_a_program_and_prints_its_exit() {
    let scratch = Scratch::new("menu-user-start");
    let folder = scratch.0.join("prog");
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join(format!("fake-agent{EXE}"));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-agent"), &program);
    let (plan, brief) = (scratch.0.join("plan.json"), scratch.0.join("brief.txt"));
    fs::write(&plan, r#"{"exit": 3}"#).unwrap();
    fs::write(&brief, "made up\n").unwrap();
    let (program, plan, brief) = (program.to_str().unwrap(), plan.to_str().unwrap(), brief.to_str().unwrap());

    let (code, out, err) = user_start(&scratch, &[program, plan, brief]);
    if cfg!(windows) && code == 2 {
        // The desktop start refused: a refusal's sentence after the verb's prefix, nothing printed, and the usage error
        // below, which does not start anything, is still checked.
        let refusals = [
            UserStartError::NoDesktop,
            UserStartError::NotTheUser,
            UserStartError::Raised,
            UserStartError::NotLowered,
        ];
        let line = |refusal: &UserStartError| format!("lazymkv-dev menu user-start: {refusal}\n");
        let lines: Vec<String> = refusals.iter().map(line).collect();
        assert_eq!(out, "");
        assert!(lines.contains(&err), "{err}");
        no_program_is_a_usage_error(&scratch);
        return;
    }
    assert_eq!((code, out.as_str(), err.as_str()), (0, "started\nexit 3\n", ""));

    // Words after PROGRAM are passed on untouched, a dash word and -h included: the stand-in refuses a call that is
    // not its two or three words with its code 64.
    let (code, out, err) = user_start(&scratch, &[program, "-h"]);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "started\nexit 64\n", ""));

    // A program that does not exist: the start's sentence on standard error, exit 2, no `started`.
    let missing = folder.join("no-such-program");
    let (code, out, err) = user_start(&scratch, &[missing.to_str().unwrap()]);
    assert_eq!((code, out.as_str()), (2, ""));
    assert!(err.starts_with("lazymkv-dev menu user-start: the start failed: "), "{err}");

    no_program_is_a_usage_error(&scratch);
}

/// No PROGRAM at all is a usage error.
fn no_program_is_a_usage_error(scratch: &Scratch) {
    let (code, out, err) = user_start(scratch, &[]);
    assert_eq!((code, out.as_str()), (2, ""));
    let required = "lazymkv-dev menu user-start: error: the following arguments are required: PROGRAM\n";
    assert!(err.ends_with(required), "{err}");
}
