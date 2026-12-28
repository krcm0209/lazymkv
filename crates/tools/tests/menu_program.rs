//! The program `lazymkv-menu` (agent mode step 4, Task 5; ST-8, T5-2, T5-4): it is named as the command, it is bound
//! only by a state file beside its own real path, a program file with a second link binds nothing, and without a
//! state, or without a verb, it ends as the command does.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::time::Duration;

use lazymkv_core::testsupport::Scratch;
use lazymkv_tools::menu_run::command::{
    bind_explorer, check_bind, prepare_work, Binding, Role, COMMAND, EXIT_REFUSED, EXPLORER_CAP_DEFAULT, STATE_FILE,
    USAGE,
};
use lazymkv_tools::menu_run::Profile;
use serde_json::{json, Value};

const PROGRAM: &str = env!("CARGO_BIN_EXE_lazymkv-menu");
const NOT_BOUND: &str = "lazymkv-menu: not bound to a job\n";

/// A copy of the built program in `cmd/` of the scratch folder, with an explorer of 150 sessions bound beside it and
/// a work folder beside `cmd/`. The made-up runtime file the bind reads is removed after the bind: `status` does not
/// need it. Gives the copy and its state.
fn bound_copy(scratch: &Scratch) -> (PathBuf, PathBuf) {
    let cmd = scratch.0.join("cmd");
    fs::create_dir_all(&cmd).unwrap();
    fs::create_dir_all(scratch.0.join("work")).unwrap();
    let copy = cmd.join(Path::new(PROGRAM).file_name().unwrap());
    fs::copy(PROGRAM, &copy).unwrap();
    let runtime = scratch.0.join("runtime.json");
    fs::write(&runtime, b"{\"made\": \"up\"}").unwrap();
    let binding = Binding {
        runtime: runtime.clone(),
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
        places: None,
    };
    let state = cmd.join(STATE_FILE);
    bind_explorer(&state, &binding, 150).unwrap();
    fs::remove_file(&runtime).unwrap();
    (copy, state)
}

/// A state of its own beside `at` in the work folder: the bound state with a cap of 7.
fn plant_state(bound: &Path, at: &Path) {
    let mut value: Value = serde_json::from_slice(&fs::read(bound).unwrap()).unwrap();
    value["cap"] = json!(7);
    fs::write(at.parent().unwrap().join(STATE_FILE), serde_json::to_vec(&value).unwrap()).unwrap();
}

/// Runs `attempt` again while it fails with `ExecutableFileBusy`, up to 20 tries 50 ms apart, and then returns its last
/// result. It is the engine's `testkit::retry_busy` (Rulings R29.c3, R29.c4), written again here because the engine
/// depends on this crate. On Linux a copy of the built program that is run at once can be refused with ETXTBSY: while
/// the copy's write handle was open, another test's thread may have forked for its own run, and that child holds the
/// handle until its own exec closes it.
fn retry_busy<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut tries = 1;
    loop {
        match attempt() {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

/// `program status`, run to its end. Every run of a copy or of a link to one goes through here, and so through
/// `retry_busy`.
fn status(program: &Path) -> Output {
    retry_busy(|| Command::new(program).arg("status").output()).unwrap()
}

/// Writes a visible skip line and gives false when `made` failed.
fn made(made: std::io::Result<()>, what: &str) -> bool {
    if let Err(error) = &made {
        eprintln!("skipped: {what} could not be made ({:?})", error.kind());
    }
    made.is_ok()
}

#[test]
fn the_program_is_named_as_the_command() {
    assert_eq!(Path::new(PROGRAM).file_stem().and_then(|stem| stem.to_str()), Some(COMMAND));
}

#[test]
fn without_a_state_beside_it_the_program_is_not_bound() {
    let ran = status(Path::new(PROGRAM));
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
    let ran = status(&copy);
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

#[cfg(unix)]
#[test]
fn a_symbolic_link_in_the_work_folder_is_resolved_to_the_bound_state() {
    let scratch = Scratch::new("program-symlink");
    let (copy, state) = bound_copy(&scratch);
    let link = scratch.0.join("work").join(COMMAND);
    if !made(std::os::unix::fs::symlink(&copy, &link), "a symbolic link") {
        return;
    }
    plant_state(&state, &link);
    let ran = status(&link);
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "sessions used 0 of 150\n", "the planted state is ignored");
}

#[cfg(unix)]
#[test]
fn a_hard_link_binds_nothing_through_either_name() {
    let scratch = Scratch::new("program-hardlink");
    let (copy, state) = bound_copy(&scratch);
    let hard = scratch.0.join("work").join(COMMAND);
    if !made(fs::hard_link(&copy, &hard), "a hard link") {
        return;
    }
    plant_state(&state, &hard);
    for program in [&hard, &copy] {
        let ran = status(program);
        assert_eq!(ran.status.code(), Some(EXIT_REFUSED), "{}", program.display());
        assert_eq!(String::from_utf8(ran.stderr).unwrap(), NOT_BOUND);
    }
}

/// The helper of this file's own runs: a start refused as busy is tried again, the error is kept after twenty tries,
/// and another error is given at once.
#[test]
fn a_start_refused_as_busy_is_retried_and_the_error_kept_after_twenty_tries() {
    let busy = || io::Error::from(io::ErrorKind::ExecutableFileBusy);
    let mut calls = 0;
    let answered = retry_busy(|| {
        calls += 1;
        if calls < 3 { Err(busy()) } else { Ok(calls) }
    });
    assert_eq!(answered.unwrap(), 3);
    let mut calls = 0;
    let refused: io::Result<()> = retry_busy(|| {
        calls += 1;
        Err(busy())
    });
    assert_eq!((refused.unwrap_err().kind(), calls), (io::ErrorKind::ExecutableFileBusy, 20));
    let mut calls = 0;
    let missing: io::Result<()> = retry_busy(|| {
        calls += 1;
        Err(io::Error::from(io::ErrorKind::NotFound))
    });
    assert_eq!((missing.unwrap_err().kind(), calls), (io::ErrorKind::NotFound, 1));
}

#[cfg(unix)]
#[test]
fn the_bound_copy_with_a_second_link_anywhere_is_not_bound() {
    let scratch = Scratch::new("program-second");
    let (copy, _) = bound_copy(&scratch);
    if !made(fs::hard_link(&copy, scratch.0.join("elsewhere")), "a hard link") {
        return;
    }
    let ran = status(&copy);
    assert_eq!(ran.status.code(), Some(EXIT_REFUSED));
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), NOT_BOUND);
}

/// The bind verb's work as its library parts do it (T8-1): the work folder prepared, the built program copied as a new
/// file beside the state, the state written last. The dev crate's tests cannot reach the built program and this
/// crate's cannot reach the verb, so the verb's own tests copy a made-up file and this one runs a real copy.
#[test]
fn a_copy_bound_the_way_the_verb_binds_it_answers() {
    let scratch = Scratch::new("program-verb-way");
    let (cmd, work) = (scratch.0.join("cmd"), scratch.0.join("work"));
    fs::create_dir_all(&cmd).unwrap();
    let runtime = scratch.0.join("runtime.json");
    fs::write(&runtime, b"{\"made\": \"up\"}").unwrap();
    let binding = Binding {
        runtime,
        disc: "d01".to_string(),
        job: "job".to_string(),
        folder: "explorer-1".to_string(),
        work: work.clone(),
        profile: Profile {
            region: "A".to_string(),
            country: "us".to_string(),
            menu_lang: "eng".to_string(),
            audio_lang: "eng".to_string(),
            pg_lang: "eng".to_string(),
        },
        maxsec: 300,
        places: None,
    };
    check_bind(&cmd, &binding, EXPLORER_CAP_DEFAULT, None).unwrap();
    prepare_work(Role::Explorer, &work, &[]).unwrap();
    let copy = cmd.join(Path::new(PROGRAM).file_name().unwrap());
    let mut source = fs::File::open(PROGRAM).unwrap();
    let mut target = fs::OpenOptions::new().write(true).create_new(true).open(&copy).unwrap();
    std::io::copy(&mut source, &mut target).unwrap();
    drop(target);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&copy).unwrap().permissions().mode();
        fs::set_permissions(&copy, fs::Permissions::from_mode(mode | 0o111)).unwrap();
    }
    bind_explorer(&cmd.join(STATE_FILE), &binding, EXPLORER_CAP_DEFAULT).unwrap();
    assert!(work.join("BRIEF.md").is_file() && work.join("scripts").is_dir());
    let ran = status(&copy);
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(ran.status.code(), Some(0));
    assert_eq!(String::from_utf8(ran.stdout).unwrap(), "sessions used 0 of 150\n");
}
