//! The start with the logged-on user's own rights (SC-2), run through this test binary as its own stand-in program:
//! `helper_child` exits with code 7 or sleeps, as `LAZYMKV_TEST_USER_START` says. The plain starter runs on every
//! system; the native start runs on Windows only, where CI's runner has no desktop of a user.

use std::io::Read;
use std::sync::mpsc;
use std::time::Duration;

use lazymkv_platform::{native_guard, plain_user_starter, UserSpawn};

/// The arguments that make this test binary run only `helper_child`.
const HELPER_ARGS: [&str; 4] = ["--exact", "helper_child", "--ignored", "--nocapture"];

/// This test binary as the program `helper_child` runs in, in `mode`.
fn helper(mode: &str) -> UserSpawn {
    UserSpawn {
        program: std::env::current_exe().unwrap(),
        args: HELPER_ARGS.map(String::from).to_vec(),
        env: vec![("LAZYMKV_TEST_USER_START".to_string(), mode.to_string())],
        cwd: std::env::temp_dir(),
    }
}

/// The stand-in program: `exit-7` writes a line to each stream, then ends the process with exit code 7; `sleep` sleeps
/// until it is ended. Any other mode returns at once.
#[test]
#[ignore]
fn helper_child() {
    match std::env::var("LAZYMKV_TEST_USER_START").as_deref() {
        Ok("exit-7") => {
            println!("helper-out");
            eprintln!("helper-err");
            std::process::exit(7);
        }
        Ok("sleep") => loop {
            std::thread::sleep(Duration::from_secs(60));
        },
        _ => {}
    }
}

#[test]
fn a_plain_start_runs_the_program_and_gives_its_exit_code() {
    let mut child = plain_user_starter(native_guard()).start(&helper("exit-7")).unwrap();
    let mut out = Vec::new();
    assert_eq!(child.take_stdout().read_to_end(&mut out).unwrap(), 0);
    let mut err = Vec::new();
    assert_eq!(child.take_stderr().read_to_end(&mut err).unwrap(), 0);
    assert_eq!(child.wait().unwrap(), Some(7));
}

#[test]
fn a_plain_start_can_be_ended() {
    let mut child = plain_user_starter(native_guard()).start(&helper("sleep")).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    child.killer().kill().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || tx.send(child.wait().map_err(|e| e.kind())).unwrap());
    let status = rx.recv_timeout(Duration::from_secs(5)).expect("the ended program did not end within 5 s");
    assert!(status.is_ok(), "{status:?}");
    assert_ne!(status, Ok(Some(0)));
}

/// CI's runner has no desktop of a user, so it sees `NoDesktop`; a machine with one starts the program lowered.
#[cfg(windows)]
#[test]
fn the_native_start_either_starts_lowered_or_names_why_not() {
    use lazymkv_platform::{native_user_starter, UserStartError};
    match native_user_starter().start(&helper("exit-7")) {
        Ok(mut child) => {
            let mut out = Vec::new();
            assert_eq!(child.take_stdout().read_to_end(&mut out).unwrap(), 0);
            assert_eq!(child.wait().unwrap(), Some(7));
        }
        Err(UserStartError::NoDesktop | UserStartError::NotTheUser | UserStartError::Raised) => {}
        Err(UserStartError::NotLowered) => {}
        Err(error @ UserStartError::Os(_)) => panic!("the native start failed: {error}"),
    }
}
