//! `lazymkvctl menu-remove` (MR3-R22) over the stand-in launcher, started for real, and the names the command shares
//! with the engine and the launcher.

mod common;

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use common::menu::runtime_v2;
use lazymkv_ctl::menu_remove::{Removal, LAUNCHER, RUNS_DIR, USER_DIR, USER_LOCK, WORK_DIR};
use lazymkv_ctl::{run_with, Env, Parts};
use lazymkv_dev::evidence::Ctx;

#[test]
fn the_removal_runs_the_stand_in() {
    let made = runtime_v2("ctl-menu-remove");
    // The command spells the work folder by its real path.
    let top = lazymkv_dev::real_path(made.root().parent().unwrap()).unwrap();
    let local = top.join("local");
    let work = local.join("lazymkv").join(WORK_DIR);
    // What the stand-in noted, read before the folder is deleted.
    let calls = RefCell::new(String::new());
    let writable = |_: &Path| false;
    let start = |program: &Path, args: &[OsString]| -> io::Result<(i32, Vec<u8>)> {
        let ran = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::inherit()).output()?;
        *calls.borrow_mut() = fs::read_to_string(work.join("fake-launch-calls.txt"))?;
        Ok((ran.status.code().unwrap_or(-1), ran.stdout))
    };
    let removal = Removal {
        raised: false,
        exe_dir: made.launcher().parent().map(Path::to_path_buf),
        local: Some(local.clone()),
        writable: &writable,
        run: &start,
    };
    let ctx = Ctx::for_test(&top);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut input: &[u8] = b"";
    let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false };
    let parts = Parts { removal: Some(removal), ..Parts::default() };
    let code = run_with(&["menu-remove".to_string()], env, parts);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()));
    assert!(String::from_utf8(out).unwrap().starts_with("removed: the container profile, the lock file and "));
    assert_eq!(calls.borrow().split_whitespace().last(), Some("teardown"));
    assert!(!work.exists());
}

#[test]
fn the_names_are_the_same_in_every_crate() {
    assert_eq!(LAUNCHER, lazymkv_engine::LAUNCHER_NAME);
    assert_eq!(WORK_DIR, lazymkv_engine::MENU_WORK_DIR);
    let launch = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("menu-launch").join("src").join("launch.rs");
    assert!(fs::read_to_string(launch).unwrap().contains(&format!("\"{USER_LOCK}\"")));
    // The engine has no public name for the runs' folders' place, so its text is read.
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("engine").join("src").join("menu_map.rs");
    let place = format!("local.join(\"{USER_DIR}\").join(\"{RUNS_DIR}\")");
    assert!(fs::read_to_string(engine).unwrap().contains(&place));
}
