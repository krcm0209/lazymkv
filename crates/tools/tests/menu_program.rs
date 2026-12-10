//! The program `lazymkv-menu` (agent mode step 4, Task 5; ST-8, T5-2): it is named as the command, it is bound only
//! by a state file beside it, and without one, or without a verb, it ends as the command does.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use lazymkv_core::testsupport::Scratch;
use lazymkv_tools::menu_run::command::{bind_explorer, Binding, COMMAND, EXIT_REFUSED, STATE_FILE, USAGE};
use lazymkv_tools::menu_run::Profile;

const PROGRAM: &str = env!("CARGO_BIN_EXE_lazymkv-menu");
const NOT_BOUND: &str = "lazymkv-menu: not bound to a job\n";

/// A copy of the built program in `cmd/` of the scratch folder, with an explorer of 150 sessions bound beside it and
/// a work folder beside `cmd/`. The runtime file it names does not exist. Gives the copy and its state.
fn bound_copy(scratch: &Scratch) -> (PathBuf, PathBuf) {
    let cmd = scratch.0.join("cmd");
    fs::create_dir_all(&cmd).unwrap();
    fs::create_dir_all(scratch.0.join("work")).unwrap();
    let copy = cmd.join(Path::new(PROGRAM).file_name().unwrap());
    fs::copy(PROGRAM, &copy).unwrap();
    let binding = Binding {
        runtime: scratch.0.join("absent-runtime.json"),
        disc: "d01".to_string(),
        job: "job".to_string(),
        folder: "explorer-1".to_string(),
        work: scratch.0.join("work"),
        profile: Profile {
            region: "A".to_string(),
            country: "us".to_string(),
            menu_lang: "eng".to_string(),
            audio_lang: "eng".to_string(),
            pg_lang: "eng".to_string(),
        },
        maxsec: 300,
    };
    let state = cmd.join(STATE_FILE);
    bind_explorer(&state, &binding, 150).unwrap();
    (copy, state)
}

#[test]
fn the_program_is_named_as_the_command() {
    assert_eq!(Path::new(PROGRAM).file_stem().and_then(|stem| stem.to_str()), Some(COMMAND));
}

#[test]
fn without_a_state_beside_it_the_program_is_not_bound() {
    let ran = Command::new(PROGRAM).arg("status").output().unwrap();
    assert_eq!(ran.status.code(), Some(EXIT_REFUSED));
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), NOT_BOUND);
    assert!(ran.stdout.is_empty());
}

#[test]
fn without_a_verb_the_program_prints_its_usage() {
    let ran = Command::new(PROGRAM).output().unwrap();
    assert_eq!(ran.status.code(), Some(EXIT_REFUSED));
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), format!("{USAGE}\n"));
    assert!(ran.stdout.is_empty());
}

#[test]
fn a_copy_beside_a_state_is_bound_to_it() {
    let scratch = Scratch::new("program-bound");
    let (copy, _) = bound_copy(&scratch);
    let ran = Command::new(&copy).arg("status").output().unwrap();
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "sessions used 0 of 150\n");
}

#[test]
fn the_old_environment_variable_binds_nothing() {
    let scratch = Scratch::new("program-env");
    let (_, state) = bound_copy(&scratch);
    let ran = Command::new(PROGRAM).arg("status").env("LAZYMKV_MENU_STATE", &state).output().unwrap();
    assert_eq!(ran.status.code(), Some(EXIT_REFUSED));
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), NOT_BOUND);
}
