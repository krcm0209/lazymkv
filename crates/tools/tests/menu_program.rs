//! The program `lazymkv-menu` (agent mode step 4, Task 5; ST-8): it is named as the command and, without a state or
//! without a verb, ends as the command does.

use std::path::Path;
use std::process::Command;

use lazymkv_tools::menu_run::command::{COMMAND, EXIT_REFUSED, STATE_ENV, USAGE};

const PROGRAM: &str = env!("CARGO_BIN_EXE_lazymkv-menu");

#[test]
fn the_program_is_named_as_the_command() {
    assert_eq!(Path::new(PROGRAM).file_stem().and_then(|stem| stem.to_str()), Some(COMMAND));
}

#[test]
fn without_a_state_the_program_is_not_bound() {
    let ran = Command::new(PROGRAM).arg("status").env_remove(STATE_ENV).output().unwrap();
    assert_eq!(ran.status.code(), Some(EXIT_REFUSED));
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "lazymkv-menu: not bound to a job\n");
    assert!(ran.stdout.is_empty());
}

#[test]
fn without_a_verb_the_program_prints_its_usage() {
    let ran = Command::new(PROGRAM).env_remove(STATE_ENV).output().unwrap();
    assert_eq!(ran.status.code(), Some(EXIT_REFUSED));
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), format!("{USAGE}\n"));
    assert!(ran.stdout.is_empty());
}
