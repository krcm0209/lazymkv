//! `lazymkv-dev menu user-start PROGRAM [ARG...]` (the engine step's task 8): starts a program through
//! `native_user_starter()` (elsewhere than Windows, a plain start) and prints `started` and `exit CODE`. The program
//! is the stand-in `fake-agent`, which ends with the exit code its made-up plan names. Nothing here names a real disc.

mod common;

use std::fs;

use lazymkv_core::testsupport::Scratch;
use lazymkv_dev::evidence::Ctx;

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

    // No PROGRAM at all is a usage error.
    let (code, out, err) = user_start(&scratch, &[]);
    assert_eq!((code, out.as_str()), (2, ""));
    let required = "lazymkv-dev menu user-start: error: the following arguments are required: PROGRAM\n";
    assert!(err.ends_with(required), "{err}");
}
