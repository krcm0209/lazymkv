//! One session through a launcher (agent mode step 4, pull request 2, Task 4): `run_session` checks the names, the
//! folders and the runtime, makes the session folder, starts the stand-in launcher with the documented command line
//! and reads back what the session left, in both result forms.

mod common;

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::menu::{profile, runtime, runtime_v2, runtime_with, MenuRoot, DRIVER_NAME_V2, MENU_SCRIPT};
use lazymkv_core::menu::log::{effect_of, parse};
#[cfg(windows)]
use lazymkv_platform::win::resist::{as_ordinary_user, resist, Resists};
use lazymkv_platform::{native_guard, GuardedChild, KillHandle, ProcessGuard, Spawn};
use lazymkv_tools::menu_build::SCRIPT_MAX_BYTES;
use lazymkv_tools::menu_run::launch::Cause;
use lazymkv_tools::menu_run::runtime::sha256_hex;
use lazymkv_tools::menu_run::session::{
    run_session, run_session_with, run_session_with_grace, Pictures, SessionEnd, SessionRefused, SessionRequest, Waits,
    FOLDER_REPLACED,
};
use lazymkv_tools::menu_run::{Profile, BUSY_TRIES, OUTPUT_MAX};

const FORMS: [&str; 2] = ["last-line", "exit-code"];
const SESSION: &str = "job/explorer-1/e001";
/// The tests' shortened grace.
const GRACE: Duration = Duration::from_secs(1);

fn request<'a>(disc: &'a str, session: &'a str, script: &'a [u8], profile: &'a Profile) -> SessionRequest<'a> {
    SessionRequest { disc, session, script, profile, maxsec: 60, pictures: Pictures::Keep }
}

fn play(m: &MenuRoot, req: &SessionRequest) -> Result<SessionEnd, SessionRefused> {
    run_session(&m.rt, &*native_guard(), &|| false, req)
}

/// One session of `MENU_SCRIPT` on `d01`, as `SESSION`.
fn play_one(m: &MenuRoot) -> SessionEnd {
    let profile = profile();
    play(m, &request("d01", SESSION, MENU_SCRIPT, &profile)).unwrap()
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn a_session_runs_and_its_log_gives_the_effect() {
    for form in FORMS {
        let m = runtime("session-runs", form);
        let end = play_one(&m);
        assert!(end.ran, "{form}");
        assert_eq!((end.exit, end.cause, end.left), (0, Cause::Exit, 0), "{form}");
        let effect = effect_of(&parse(&end.log)).unwrap();
        assert_eq!(effect.playlist, "00800");
        assert_eq!(end.pictures, ["a1"]);
        assert!(end.skipped.is_empty(), "{form}: {:?}", end.skipped);
        assert_eq!(end.folder, m.session_dir(SESSION));
        assert!(end.folder.join("a1.png").is_file() && end.folder.join("a1_half.png").is_file());
        assert!(!end.folder.join("a1.ppm").exists());
        assert_eq!(fs::read(end.folder.join("script.txt")).unwrap(), MENU_SCRIPT);
        assert!(end.seconds > 0.0);
        // The stand-in writes its own stdout.txt as a last-line launcher does; with exit-code the tool keeps the
        // launcher's output there.
        let kept = fs::read_to_string(end.folder.join("stdout.txt")).unwrap();
        assert!(kept.contains("fake-menu-runtime: played 5 script lines"), "{form}: {kept}");
    }
}

#[test]
fn with_pictures_dropped_no_picture_is_left() {
    for form in FORMS {
        let m = runtime("session-drop", form);
        let profile = profile();
        let req = SessionRequest { pictures: Pictures::Drop, ..request("d01", SESSION, MENU_SCRIPT, &profile) };
        let end = play(&m, &req).unwrap();
        assert!(end.ran);
        assert!(end.pictures.is_empty());
        assert!(end.skipped.is_empty(), "{:?}", end.skipped);
        let pictures: Vec<String> =
            files_in(&end.folder).into_iter().filter(|name| name.ends_with(".ppm") || name.ends_with(".png")).collect();
        assert!(pictures.is_empty(), "{form}: {pictures:?}");
        assert!(effect_of(&parse(&end.log)).is_ok());
    }
}

#[test]
fn a_dropped_session_keeps_no_picture_whatever_its_shots_are_called() {
    let script = b"key DOWN\nkey ENTER\nuntil PLAYLIST 800 30000\nshot a1\nshot menutop\nstate\n";
    for form in FORMS {
        let m = runtime("session-drop-names", form);
        let profile = profile();
        let req = SessionRequest { pictures: Pictures::Drop, ..request("d01", SESSION, script, &profile) };
        let end = play(&m, &req).unwrap();
        assert!(end.ran, "{form}");
        assert!(end.pictures.is_empty(), "{form}: {:?}", end.pictures);
        assert!(end.skipped.is_empty(), "{form}: {:?}", end.skipped);
        let pictures: Vec<String> =
            files_in(&end.folder).into_iter().filter(|name| name.ends_with(".ppm") || name.ends_with(".png")).collect();
        assert!(pictures.is_empty(), "{form}: {pictures:?}");
    }
}

#[test]
fn the_launcher_gets_the_documented_command_line() {
    for form in FORMS {
        let m = runtime("session-args", form);
        let profile = profile();
        let req = SessionRequest { maxsec: 300, ..request("d01", SESSION, MENU_SCRIPT, &profile) };
        let end = play(&m, &req).unwrap();
        let root = m.root();
        let text = |path: &Path| path.to_str().unwrap().to_string();
        let disc = text(&root.join("disc").join("d01"));
        let session = text(&root.join("run").join("job").join("explorer-1").join("e001"));
        let driver = text(&root.join("bin").join("menu_drive"));
        let script = text(&Path::new(&session).join("script.txt"));
        let state = text(&Path::new(&session).join("state"));
        let mut want: Vec<String> = Vec::new();
        if form == "last-line" {
            want.extend(["--time-cap", "360"].map(String::from));
        }
        want.push("--mitigations".to_string());
        want.extend([disc.clone(), session.clone(), driver, disc, session.clone(), script]);
        want.extend(["-maxsec", "300", "-persist"].map(String::from));
        want.push(state);
        let options = "-region A -country us -menulang eng -audiolang fra -pglang deu";
        want.extend(options.split(' ').map(String::from));
        let given = fs::read_to_string(end.folder.join("fake-args.txt")).unwrap();
        assert_eq!(given.lines().map(String::from).collect::<Vec<_>>(), want, "{form}");
    }
}

#[test]
fn an_existing_session_folder_is_refused_and_untouched() {
    let m = runtime("session-exists", "last-line");
    let folder = m.session_dir(SESSION);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("note"), b"kept").unwrap();
    let profile = profile();
    assert_eq!(play(&m, &request("d01", SESSION, MENU_SCRIPT, &profile)), Err(SessionRefused::Exists));
    assert_eq!(files_in(&folder), ["note"]);
    assert_eq!(fs::read(folder.join("note")).unwrap(), b"kept");
    // A plain file where the session folder would be is refused the same way.
    fs::write(m.session_dir("job/explorer-1/e002"), b"x").unwrap();
    let req = request("d01", "job/explorer-1/e002", MENU_SCRIPT, &profile);
    assert_eq!(play(&m, &req), Err(SessionRefused::Exists));
}

#[test]
fn a_name_with_a_separator_a_parent_step_a_space_or_65_characters_is_refused_before_anything_is_made() {
    let m = runtime("session-names", "last-line");
    let profile = profile();
    let long = "a".repeat(65);
    let long_session = format!("job/explorer-1/{long}");
    let discs = ["d/01", "..", "d 01", "", "d01\\x", long.as_str()];
    let sessions = [
        "job",
        "job/explorer-1/e001/x",
        "job/../e001",
        "job/e 001",
        "job//e001",
        "/job/e001",
        "job/e001/",
        "job\\explorer-1\\e001",
        long_session.as_str(),
    ];
    let mut cases: Vec<SessionRequest> = Vec::new();
    for disc in discs {
        cases.push(request(disc, SESSION, MENU_SCRIPT, &profile));
    }
    for session in sessions {
        cases.push(request("d01", session, MENU_SCRIPT, &profile));
    }
    for maxsec in [0, 3601] {
        cases.push(SessionRequest { maxsec, ..request("d01", SESSION, MENU_SCRIPT, &profile) });
    }
    let big = vec![b'#'; SCRIPT_MAX_BYTES as usize + 1];
    cases.push(request("d01", SESSION, &big, &profile));
    for req in &cases {
        assert!(matches!(play(&m, req), Err(SessionRefused::Name(_))), "{} {} {}", req.disc, req.session, req.maxsec);
        assert!(!m.root().join("run").exists(), "{} {}", req.disc, req.session);
    }
    // The bounds themselves are taken: a session of two names, one second and the largest script.
    let at_most = vec![b'#'; SCRIPT_MAX_BYTES as usize];
    let req = SessionRequest { maxsec: 1, ..request("d01", "job/e001", &at_most, &profile) };
    assert!(play(&m, &req).unwrap().ran);
}

#[test]
fn a_session_inside_a_session_is_refused() {
    let m = runtime("session-nested", "last-line");
    let profile = profile();
    assert!(play_one(&m).ran);
    let inside = format!("{SESSION}/e002");
    // Three names at most, so a session inside a session of three names is a name fault; one of two names inside
    // a session of two is a folder fault.
    assert!(matches!(play(&m, &request("d01", &inside, MENU_SCRIPT, &profile)), Err(SessionRefused::Name(_))));
    let first = request("d01", "job/e001", MENU_SCRIPT, &profile);
    assert!(play(&m, &first).unwrap().ran);
    let nested = request("d01", "job/e001/e002", MENU_SCRIPT, &profile);
    assert!(matches!(play(&m, &nested), Err(SessionRefused::Name(_))));
    assert!(!m.session_dir("job/e001/e002").exists());
    // A folder that holds only a script is a session too.
    fs::create_dir_all(m.session_dir("job/other")).unwrap();
    fs::write(m.session_dir("job/other/script.txt"), b"").unwrap();
    let under = request("d01", "job/other/e003", MENU_SCRIPT, &profile);
    assert!(matches!(play(&m, &under), Err(SessionRefused::Name(_))));
}

#[test]
fn a_link_on_the_session_path_or_a_disc_that_is_no_folder_is_refused() {
    let m = runtime("session-links", "last-line");
    let profile = profile();
    let elsewhere = m.scratch.0.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::create_dir_all(m.root().join("run")).unwrap();
    if link_dir(&elsewhere, &m.root().join("run").join("job")) {
        assert!(matches!(play(&m, &request("d01", SESSION, MENU_SCRIPT, &profile)), Err(SessionRefused::Name(_))));
        assert!(files_in(&elsewhere).is_empty(), "nothing is made through the link");
    } else {
        eprintln!("skipped a part: this system cannot make a link here");
    }
    let missing = request("d02", "other/e001", MENU_SCRIPT, &profile);
    assert!(matches!(play(&m, &missing), Err(SessionRefused::Name(_))));
    fs::write(m.root().join("disc").join("d03"), b"x").unwrap();
    let file = request("d03", "other/e001", MENU_SCRIPT, &profile);
    assert!(matches!(play(&m, &file), Err(SessionRefused::Name(_))));
    if link_dir(&m.root().join("disc").join("d01"), &m.root().join("disc").join("d04")) {
        let linked = request("d04", "other/e009", MENU_SCRIPT, &profile);
        assert!(matches!(play(&m, &linked), Err(SessionRefused::Name(_))));
    }
}

/// Makes `link` a link to the folder `target`; false where the system does not allow it.
fn link_dir(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    made.is_ok()
}

#[test]
fn a_changed_runtime_file_starts_nothing() {
    let m = runtime("session-changed", "last-line");
    let driver = m.root().join("bin").join("menu_drive");
    let kept = fs::read(&driver).unwrap();
    fs::write(&driver, b"changed").unwrap();
    assert_ne!(sha256_hex(b"changed"), sha256_hex(&kept));
    let profile = profile();
    let refused = play(&m, &request("d01", SESSION, MENU_SCRIPT, &profile));
    assert_eq!(refused, Err(SessionRefused::RuntimeChanged("bin/menu_drive".to_string())));
    // A-M3: the files are checked under the root's lock, so `ROOT/run` (the lock's folder) is made, but no session
    // folder or job folder.
    assert!(!m.root().join("run").join("job").exists());
    // The lock is not held after the refusal: with the driver put back, the next session runs.
    fs::write(&driver, &kept).unwrap();
    assert!(play(&m, &request("d01", SESSION, MENU_SCRIPT, &profile)).unwrap().ran);
}

#[test]
fn the_launcher_gets_only_path_and_the_documented_variables() {
    // A made-up variable of this test process: a launcher that inherited the environment would see it.
    std::env::set_var("LAZYMKV_MADE_UP_SECRET_FOR_TEST", "x");
    for form in FORMS {
        let m = runtime_with("session-env", form, Some("env"));
        let end = play_one(&m);
        assert!(end.ran, "{form}");
        let lines = fs::read_to_string(end.folder.join("fake-env.txt")).unwrap();
        let names: Vec<&str> = lines.lines().filter(|line| !line.starts_with("PATH=")).collect();
        assert!(!names.contains(&"LAZYMKV_MADE_UP_SECRET_FOR_TEST"), "{form}: {names:?}");
        // Windows keeps the parent's own spelling of a passed name (`Path`, say).
        assert!(names.iter().any(|name| name.eq_ignore_ascii_case("PATH")), "{form}: {names:?}");
        #[cfg(unix)]
        {
            // FW-2: on Unix the launcher gets PATH, fixed, and nothing else of this process.
            assert_eq!(names, ["PATH"], "{form}");
            let path: Vec<&str> = lines.lines().filter(|line| line.starts_with("PATH=")).collect();
            assert_eq!(path, ["PATH=/usr/bin:/bin"], "{form}");
        }
    }
}

#[test]
fn a_session_folder_swapped_for_a_new_real_folder_reads_the_new_folder_and_is_not_seen_as_replaced() {
    // C-M8(b): a disc's program that moves the session folder away and makes a new real folder in its place cannot
    // be told from the session's own folder; the session reads the empty new folder.
    let m = runtime_with("session-swap", "last-line", Some("swap-folder"));
    let end = play_one(&m);
    assert!(end.ran);
    assert!(!end.replaced);
    assert!(end.log.is_empty() && end.pictures.is_empty(), "{:?}", end.pictures);
    assert!(m.session_dir(&format!("{SESSION}-moved")).join("a1.ppm").is_file(), "the old folder is kept, unread");
}

#[test]
fn a_session_folder_replaced_by_a_link_is_read_as_nothing_and_said_to_be_replaced() {
    let m = runtime_with("session-link-folder", "last-line", Some("link-folder"));
    let end = play_one(&m);
    if end.exit == 77 {
        eprintln!("skipped: this system cannot make a link here");
        return;
    }
    assert!(end.ran);
    assert!(end.replaced, "{:?}", end.skipped);
    assert!(end.log.is_empty() && end.pictures.is_empty());
    assert!(end.skipped.iter().any(|(_, reason)| *reason == FOLDER_REPLACED), "{:?}", end.skipped);
    assert!(m.session_dir(&format!("{SESSION}-moved")).join("a1.ppm").is_file(), "nothing read through the link");
}

#[test]
fn a_refused_launch_did_not_run() {
    for form in FORMS {
        let m = runtime_with("session-refuse", form, Some("refuse"));
        let end = play_one(&m);
        assert!(!end.ran, "{form}");
        assert_eq!(end.exit, 64, "{form}");
        if form == "last-line" {
            assert_eq!(end.cause, Cause::Refused);
        } else {
            assert_eq!(end.cause, Cause::Exit);
            let kept = fs::read_to_string(end.folder.join("stdout.txt")).unwrap();
            assert!(kept.contains("sbrun: refused"), "{kept}");
        }
        assert!(end.log.is_empty() && end.skipped.is_empty(), "{form}: {:?}", end.skipped);
    }
}

#[test]
fn a_busy_launcher_did_not_run() {
    let m = runtime_with("session-busy", "last-line", Some("busy"));
    let end = play_one(&m);
    assert!(!end.ran);
    assert_eq!((end.exit, end.cause), (70, Cause::Setup));
}

#[test]
fn java_that_could_not_start_did_not_run() {
    let m = runtime_with("session-jvm", "last-line", Some("jvm"));
    let end = play_one(&m);
    assert!(!end.ran);
    assert_eq!((end.exit, end.cause), (66, Cause::Exit));
    assert!(!end.log.is_empty(), "the log's first line is still read");
}

#[test]
fn a_driver_that_fails_ran_and_its_log_is_kept() {
    for form in FORMS {
        let m = runtime_with("session-exit3", form, Some("exit3"));
        let end = play_one(&m);
        assert!(end.ran, "{form}");
        assert_eq!((end.exit, end.cause), (3, Cause::Exit), "{form}");
        assert!(effect_of(&parse(&end.log)).is_ok());
    }
}

#[test]
fn a_launcher_that_hangs_is_ended_and_the_session_ran() {
    for form in FORMS {
        let m = runtime_with("session-hang", form, Some("hang"));
        let profile = profile();
        let req = SessionRequest { maxsec: 1, ..request("d01", SESSION, MENU_SCRIPT, &profile) };
        let started = Instant::now();
        let end = run_session_with_grace(&m.rt, &*native_guard(), &|| false, &req, GRACE).unwrap();
        let took = started.elapsed();
        // The cap is maxsec + grace with exit-code and maxsec + 2 grace with last-line.
        let cap = if form == "last-line" { Duration::from_secs(3) } else { Duration::from_secs(2) };
        assert!(took >= cap, "{form}: {took:?}");
        assert!(took < Duration::from_secs(30), "{form}: {took:?}");
        assert!(end.ran, "{form}");
        assert_eq!(end.cause, Cause::Killed, "{form}");
        // A killed process has no exit code on Unix; a Job Object's kill gives one on Windows.
        if form == "exit-code" {
            assert_eq!(end.exit, -9);
        } else if cfg!(unix) {
            assert_eq!(end.exit, -1);
        }
        assert!(String::from_utf8_lossy(&end.log).contains("menu_drive start: "));
    }
}

#[test]
fn a_last_line_launcher_gets_the_time_cap_of_its_shortened_grace() {
    let m = runtime("session-cap", "last-line");
    let profile = profile();
    let req = SessionRequest { maxsec: 5, ..request("d01", SESSION, MENU_SCRIPT, &profile) };
    let grace = Duration::from_millis(1500);
    let end = run_session_with_grace(&m.rt, &*native_guard(), &|| false, &req, grace).unwrap();
    let given = fs::read_to_string(end.folder.join("fake-args.txt")).unwrap();
    assert_eq!(given.lines().take(2).collect::<Vec<_>>(), ["--time-cap", "7"], "5 s and 1.5 s rounded up");
}

#[test]
fn cancel_ends_a_session_at_once() {
    for form in FORMS {
        let m = runtime_with("session-cancel", form, Some("hang"));
        let profile = profile();
        let log = m.session_dir(SESSION).join("log.txt");
        let cancel = || fs::read(&log).is_ok_and(|text| text.ends_with(b"\n"));
        let started = Instant::now();
        let end = run_session(&m.rt, &*native_guard(), &cancel, &request("d01", SESSION, MENU_SCRIPT, &profile));
        let end = end.unwrap();
        assert!(started.elapsed() < Duration::from_secs(30), "{form}: far below the cap of 120 s or more");
        assert_eq!(end.cause, Cause::Killed, "{form}");
        assert!(end.ran, "{form}");
    }
}

#[test]
fn output_past_the_limit_is_dropped_and_the_last_line_is_still_read() {
    for form in FORMS {
        let m = runtime_with("session-loud", form, Some("loud"));
        let end = play_one(&m);
        assert!(end.ran, "{form}");
        assert_eq!((end.exit, end.cause, end.left), (0, Cause::Exit, 0), "{form}");
        if form == "exit-code" {
            let kept = fs::metadata(end.folder.join("stdout.txt")).unwrap().len();
            assert!(kept > 0 && kept <= OUTPUT_MAX as u64, "{kept}");
        }
    }
}

#[test]
fn a_missing_last_line_is_a_setup_fault() {
    let m = runtime_with("session-no-line", "last-line", Some("no-line"));
    let end = play_one(&m);
    assert!(!end.ran);
    assert_eq!((end.exit, end.cause), (0, Cause::Setup));
}

#[test]
fn a_process_left_behind_is_reported() {
    let m = runtime_with("session-left", "last-line", Some("left"));
    let end = play_one(&m);
    assert!(end.ran);
    assert_eq!(end.left, 1);
}

#[test]
fn a_process_that_keeps_the_output_open_does_not_hold_the_session() {
    for form in FORMS {
        let m = runtime_with("session-orphan", form, Some("orphan"));
        let started = Instant::now();
        let end = play_one(&m);
        let took = started.elapsed();
        assert!(took < Duration::from_secs(12), "{form}: {took:?}, far below the sleeper's 20 s");
        assert!(end.ran, "{form}");
        assert_eq!(effect_of(&parse(&end.log)).unwrap().playlist, "00800");
        // On Windows the Job Object may end the sleeper with the launcher.
        if cfg!(unix) {
            assert!(end.left >= 1, "{form}");
            assert_eq!((end.exit, end.cause), (0, Cause::Exit), "{form}: the last line was kept");
        }
    }
}

#[test]
fn a_log_that_is_a_link_gives_an_empty_log_and_a_reason() {
    let m = runtime_with("session-log-link", "last-line", Some("log-link"));
    let end = play_one(&m);
    if end.exit == 77 {
        eprintln!("skipped: this system cannot make a symbolic link here");
        return;
    }
    assert!(end.ran);
    assert!(end.log.is_empty());
    assert!(end.skipped.contains(&("log.txt".to_string(), "not a plain file")), "{:?}", end.skipped);
}

#[test]
fn a_picture_with_a_false_header_is_skipped() {
    let m = runtime_with("session-big-ppm", "last-line", Some("big-ppm"));
    let end = play_one(&m);
    assert!(end.ran);
    assert!(end.pictures.is_empty());
    assert_eq!(end.skipped, [("a1.ppm".to_string(), "not a picture")]);
    assert!(end.folder.join("a1.ppm").is_file(), "a skipped picture is left as it was");
}

#[test]
fn two_sessions_of_one_root_do_not_overlap() {
    let m = runtime_with("session-lock", "last-line", Some("hang"));
    m.add_disc("d02", None);
    let profile = profile();
    let (first, second) = ("job/explorer-1/e001", "job/explorer-1/e002");
    let first_log = m.session_dir(first).join("log.txt");
    let second_dir = m.session_dir(second);
    let (release, overlap) = (AtomicBool::new(false), AtomicBool::new(false));
    let guard = native_guard();
    std::thread::scope(|scope| {
        let hanging = scope.spawn(|| {
            // While the first session runs, the second's folder must not appear.
            let cancel = || {
                if second_dir.exists() {
                    overlap.store(true, Ordering::SeqCst);
                }
                release.load(Ordering::SeqCst)
            };
            run_session(&m.rt, &*guard, &cancel, &request("d01", first, MENU_SCRIPT, &profile)).unwrap()
        });
        let started = Instant::now();
        while !fs::read(&first_log).is_ok_and(|text| text.ends_with(b"\n")) {
            assert!(started.elapsed() < Duration::from_secs(20), "the first session did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        let waiting = scope.spawn(|| play(&m, &request("d02", second, MENU_SCRIPT, &profile)).unwrap());
        std::thread::sleep(Duration::from_millis(1000));
        assert!(!second_dir.exists(), "the second session waits for the first");
        release.store(true, Ordering::SeqCst);
        let ended = hanging.join().unwrap();
        let after = waiting.join().unwrap();
        assert_eq!(ended.cause, Cause::Killed);
        assert!(after.ran);
        assert_eq!(effect_of(&parse(&after.log)).unwrap().playlist, "00800");
    });
    assert!(!overlap.load(Ordering::SeqCst));
}

#[cfg(unix)]
#[test]
fn a_session_folder_that_cannot_be_listed_is_not_said_to_be_replaced() {
    use std::os::unix::fs::PermissionsExt;
    // C-M1: a folder that is still a real folder but that cannot be read gives reasons, not `replaced`.
    let m = runtime_with("session-lock-folder", "last-line", Some("lock-folder"));
    let end = play_one(&m);
    let readable = fs::read_dir(&end.folder).is_ok();
    fs::set_permissions(&end.folder, fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        eprintln!("skipped: this account can read a folder without permissions");
        return;
    }
    assert!(end.ran);
    assert!(!end.replaced, "{:?}", end.skipped);
    assert!(end.log.is_empty() && end.pictures.is_empty());
    assert!(!end.skipped.is_empty() && end.skipped.iter().all(|(_, reason)| *reason != FOLDER_REPLACED));
}

/// The tests' waits of a v2 session: no pause between two tries of a busy launcher, and a limit on them that no slow
/// machine reaches.
const V2_WAITS: Waits = Waits {
    grace: Duration::from_secs(60),
    outside: Duration::from_secs(180),
    busy_pause: Duration::ZERO,
    busy_limit: Duration::from_secs(600),
    held_limit: Duration::from_secs(5),
};

/// One session of `MENU_SCRIPT` on `d01` of a v2 runtime, as `SESSION`, with `V2_WAITS`.
fn play_v2(m: &MenuRoot) -> Result<SessionEnd, SessionRefused> {
    let profile = profile();
    let req = request("d01", SESSION, MENU_SCRIPT, &profile);
    run_session_with(&m.rt, &*native_guard(), &|| false, &req, &V2_WAITS)
}

/// A v2 runtime whose disc `d01` has `fault`.
fn v2_with(tag: &str, fault: &str) -> MenuRoot {
    let m = runtime_v2(tag);
    m.add_disc("d01", Some(fault));
    m
}

/// How many launches the stand-in was asked for.
fn launches(m: &MenuRoot) -> usize {
    let calls = fs::read_to_string(m.root().join("fake-launch-calls.txt")).unwrap_or_default();
    calls.lines().filter(|line| *line == "launch").count()
}

/// The system's process guard, with the working folder and the arguments of every start written down.
struct Watching(Arc<dyn ProcessGuard>, Mutex<Vec<(Option<PathBuf>, Vec<String>)>>);

impl ProcessGuard for Watching {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        self.1.lock().unwrap().push((spawn.cwd.clone(), spawn.args.clone()));
        self.0.spawn(spawn)
    }
}

#[test]
fn the_launcher_gets_the_v2_command_line() {
    let m = runtime_v2("session-v2-args");
    let profile = profile();
    let req = SessionRequest { maxsec: 300, ..request("d01", SESSION, MENU_SCRIPT, &profile) };
    let guard = Watching(native_guard(), Mutex::new(Vec::new()));
    let end = run_session(&m.rt, &guard, &|| false, &req).unwrap();
    assert!(end.ran && !end.uncleaned);
    assert_eq!(effect_of(&parse(&end.log)).unwrap().playlist, "00800");
    assert_eq!(end.line.as_ref().unwrap().text, "SBRUN rc=0 cause=exit seconds=1.0 peak_mb=1 left=0 station=new");
    let text = |path: &Path| path.to_str().unwrap().to_string();
    let work = text(m.root());
    let programs = text(&m.rt.programs);
    let java = text(m.rt.java_home.as_ref().unwrap());
    let disc = text(&m.root().join("disc").join("d01"));
    let folder = m.root().join("run").join("job").join("explorer-1").join("e001");
    let session = text(&folder);
    let driver = text(&m.rt.programs.join(DRIVER_NAME_V2));
    let (script, state) = (text(&folder.join("script.txt")), text(&folder.join("state")));
    let mut want: Vec<&str> = vec!["--time-cap", "360", "--programs", &programs, "--work", &work, "--java-home", &java];
    want.extend([&disc, &session, &driver, &disc, &session, &script].map(String::as_str));
    want.extend(["-maxsec", "300", "-persist", &state]);
    want.extend("-region A -country us -menulang eng -audiolang fra -pglang deu".split(' '));
    let want: Vec<String> = want.into_iter().map(String::from).collect();
    assert_eq!(*guard.1.lock().unwrap(), [(Some(m.root().to_path_buf()), want)], "one start, in the work folder");
}

#[test]
fn a_busy_answer_is_tried_again_and_counts_nothing() {
    let m = runtime_v2("session-v2-busy");
    fs::write(m.root().join("fake-launch.json"), br#"{"busy_first": 2}"#).unwrap();
    let end = play_v2(&m).unwrap();
    assert!(end.ran);
    assert_eq!((end.exit, end.cause, end.left), (0, Cause::Exit, 0));
    assert_eq!(effect_of(&parse(&end.log)).unwrap().playlist, "00800");
    assert_eq!(launches(&m), 3);
    assert_eq!(files_in(&m.session_dir("job/explorer-1")), ["e001"]);
}

#[test]
fn thirty_busy_answers_end_the_session_as_not_run() {
    let m = runtime_v2("session-v2-busy-30");
    fs::write(m.root().join("fake-launch.json"), br#"{"busy_first": 99}"#).unwrap();
    let end = play_v2(&m).unwrap();
    assert!(!end.ran);
    assert!(end.line.unwrap().busy());
    assert_eq!((end.exit, end.cause), (70, Cause::Setup));
    assert_eq!((launches(&m), BUSY_TRIES), (30, 30));
}

/// The system's process guard, counting what has ended of the processes it started: each one's wait, and each of its
/// two streams once its reader has let go of it.
struct Counting(Arc<dyn ProcessGuard>, Arc<AtomicUsize>);

/// A child of `Counting`.
struct CountedChild(Box<dyn GuardedChild>, Arc<AtomicUsize>);

impl ProcessGuard for Counting {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        Ok(Box::new(CountedChild(self.0.spawn(spawn)?, Arc::clone(&self.1))))
    }
}

impl GuardedChild for CountedChild {
    fn take_stdout(&mut self) -> Box<dyn Read + Send> {
        Box::new(CountedStream(self.0.take_stdout(), Arc::clone(&self.1)))
    }

    fn take_stderr(&mut self) -> Box<dyn Read + Send> {
        Box::new(CountedStream(self.0.take_stderr(), Arc::clone(&self.1)))
    }

    fn killer(&self) -> KillHandle {
        self.0.killer()
    }

    fn wait(&mut self) -> io::Result<Option<i32>> {
        let waited = self.0.wait();
        self.1.fetch_add(1, Ordering::SeqCst);
        waited
    }
}

/// One stream of a child of `Counting`; it is counted when it is dropped, after its reader kept all of it.
struct CountedStream(Box<dyn Read + Send>, Arc<AtomicUsize>);

impl Read for CountedStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Drop for CountedStream {
    fn drop(&mut self) {
        self.1.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_cancel_ends_the_pause_of_a_busy_launcher() {
    let m = runtime_v2("session-v2-busy-cancel");
    fs::write(m.root().join("fake-launch.json"), br#"{"busy_first": 99}"#).unwrap();
    let profile = profile();
    let req = request("d01", SESSION, MENU_SCRIPT, &profile);
    // The cancel comes only once the first launcher has ended by itself and its whole answer was read, so it cannot end
    // that launcher; without it the pause would be a minute.
    let ended = Arc::new(AtomicUsize::new(0));
    let guard = Counting(native_guard(), Arc::clone(&ended));
    let waits = Waits { busy_pause: Duration::from_secs(60), ..V2_WAITS };
    let started = Instant::now();
    let end = run_session_with(&m.rt, &guard, &|| ended.load(Ordering::SeqCst) >= 3, &req, &waits).unwrap();
    assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
    assert!(!end.ran);
    assert!(end.line.as_ref().is_some_and(|line| line.busy()), "{end:?}");
    assert_eq!(launches(&m), 1, "no second try");
}

#[test]
fn the_busy_tries_end_at_their_time_limit() {
    let m = runtime_v2("session-v2-busy-limit");
    fs::write(m.root().join("fake-launch.json"), br#"{"busy_first": 99}"#).unwrap();
    let profile = profile();
    let req = request("d01", SESSION, MENU_SCRIPT, &profile);
    let waits = Waits { busy_limit: Duration::ZERO, ..V2_WAITS };
    let end = run_session_with(&m.rt, &*native_guard(), &|| false, &req, &waits).unwrap();
    assert!(!end.ran);
    assert!(end.line.unwrap().busy());
    assert_eq!(launches(&m), 1);
}

#[test]
fn a_test_builds_line_is_refused() {
    let m = v2_with("session-v2-test-build", "test-build");
    assert_eq!(play_v2(&m), Err(SessionRefused::TestBuild));
    assert_eq!(launches(&m), 1);
    assert!(!m.session_dir(SESSION).exists(), "the session folder is removed again");
}

#[test]
fn a_late_failure_did_not_run_and_keeps_its_call() {
    let m = v2_with("session-v2-late", "late-setup");
    let end = play_v2(&m).unwrap();
    assert!(!end.ran);
    assert_eq!((end.exit, end.cause), (70, Cause::Setup));
    assert_eq!(end.line.unwrap().call.as_deref(), Some("CreateProcessAsUserW"));
}

#[test]
fn a_v2_session_that_left_a_process_ran() {
    let m = v2_with("session-v2-left", "left");
    let end = play_v2(&m).unwrap();
    assert!(end.ran, "ran=1 stands above cause=setup");
    assert_eq!((end.exit, end.cause, end.left), (70, Cause::Setup, 1));
    assert_eq!(effect_of(&parse(&end.log)).unwrap().playlist, "00800");
}

#[test]
fn a_session_path_past_200_is_refused_before_the_launch() {
    let m = runtime_v2(&format!("session-v2-long-{}", "x".repeat(50)));
    let profile = profile();
    let session = format!("{}/{}", "j".repeat(64), "e".repeat(64));
    let refused = play(&m, &request("d01", &session, MENU_SCRIPT, &profile));
    assert_eq!(refused, Err(SessionRefused::Name("the session's path is too long")));
    assert_eq!(launches(&m), 0);
    assert!(!m.root().join("run").exists(), "nothing was made");
}

#[cfg(unix)]
#[test]
fn a_v2_path_that_is_not_text_is_refused_before_the_launch() {
    use std::os::unix::ffi::OsStringExt;
    let mut m = runtime_v2("session-v2-not-text");
    let home = std::ffi::OsString::from_vec(b"/made-up/\xff/java".to_vec());
    m.rt.java_home = Some(PathBuf::from(home));
    assert_eq!(play_v2(&m), Err(SessionRefused::Name("a path of the runtime is not plain text")));
    assert_eq!(launches(&m), 0);
    assert!(!m.root().join("run").exists(), "nothing was made");
}

#[test]
fn the_launcher_is_ended_after_its_time_and_the_outside_time() {
    let m = v2_with("session-v2-hang", "hang");
    let profile = profile();
    let req = SessionRequest { maxsec: 1, ..request("d01", SESSION, MENU_SCRIPT, &profile) };
    let waits = Waits { grace: Duration::from_millis(100), outside: Duration::from_millis(200), ..V2_WAITS };
    let started = Instant::now();
    let end = run_session_with(&m.rt, &*native_guard(), &|| false, &req, &waits).unwrap();
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(1300) && took < Duration::from_secs(30), "{took:?}");
    assert_eq!(end.cause, Cause::Killed);
    assert!(end.line.is_none());
}

/// Another session of `MENU_SCRIPT` on `disc`, with `V2_WAITS`.
fn play_v2_as(m: &MenuRoot, disc: &str, session: &str) -> Result<SessionEnd, SessionRefused> {
    let profile = profile();
    let req = request(disc, session, MENU_SCRIPT, &profile);
    run_session_with(&m.rt, &*native_guard(), &|| false, &req, &V2_WAITS)
}

/// The next session, of a disc without a fault, runs, and nothing is noted after it.
fn the_next_runs(m: &MenuRoot) {
    m.add_disc("d02", None);
    let next = play_v2_as(m, "d02", "job/explorer-1/e009").unwrap();
    assert!(next.ran && !next.uncleaned);
    assert!(!m.root().join("uncleaned.txt").exists());
}

/// The files of a rebuilt session of `MENU_SCRIPT`.
const REBUILT: [&str; 6] = ["a1.png", "a1_half.png", "launch.txt", "log.txt", "script.txt", "stdout.txt"];

#[test]
fn what_a_program_left_is_gone_after_the_session() {
    let m = v2_with("session-v2-leave", "leave-files");
    let end = play_v2(&m).unwrap();
    assert!(end.ran && !end.uncleaned);
    assert_eq!(end.folder, m.session_dir(SESSION));
    assert_eq!(files_in(&end.folder), REBUILT);
    assert_eq!(effect_of(&parse(&end.log)).unwrap().playlist, "00800");
    assert_eq!(fs::read(end.folder.join("log.txt")).unwrap(), end.log);
    assert_eq!(fs::read(end.folder.join("script.txt")).unwrap(), MENU_SCRIPT);
    assert_eq!(end.pictures, ["a1"]);
    assert!(end.skipped.is_empty(), "{:?}", end.skipped);
    let line = fs::read_to_string(end.folder.join("launch.txt")).unwrap();
    assert_eq!(line, end.line.unwrap().text);
    assert!(!m.root().join("uncleaned.txt").exists() && !m.root().join("kept").exists());
}

#[cfg(unix)]
#[test]
fn an_unremovable_session_stops_the_next_launch() {
    use std::os::unix::fs::PermissionsExt;
    let m = v2_with("session-v2-keep-out", "keep-out");
    let first = play_v2(&m).unwrap();
    let noted = fs::read_to_string(m.root().join("uncleaned.txt"));
    let next = play_v2_as(&m, "d01", "job/explorer-1/e002");
    let state = m.session_dir(SESSION).join("state");
    fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(first.ran && first.uncleaned);
    assert_eq!(noted.unwrap(), format!("{SESSION}\n"));
    // The end names the runner's own copy, not the folder that is half deleted.
    assert!(first.folder.starts_with(m.root().join("kept")), "{:?}", first.folder);
    assert_eq!(files_in(&first.folder), REBUILT);
    assert_eq!(first.pictures, ["a1"]);
    assert_eq!(next, Err(SessionRefused::Unclean));
    assert_eq!(launches(&m), 1);
    assert!(!m.session_dir("job/explorer-1/e002").exists());
    the_next_runs(&m);
    assert!(!m.session_dir(SESSION).exists());
}

/// The system's process guard for a thread that has a user's ordinary rights: the start is made on a thread of its own,
/// so with the process's rights, which it needs. As the child ends, it leaves a folder at the path given, with one file
/// and the list that `Resists` says.
#[cfg(windows)]
struct Leaving(Arc<dyn ProcessGuard>, Option<(PathBuf, Resists)>);

#[cfg(windows)]
impl ProcessGuard for Leaving {
    fn spawn(&self, spawn: &Spawn) -> io::Result<Box<dyn GuardedChild>> {
        let child = std::thread::scope(|scope| scope.spawn(|| self.0.spawn(spawn)).join().unwrap())?;
        Ok(Box::new(LeavingChild(child, self.1.clone())))
    }
}

/// A child of `Leaving`.
#[cfg(windows)]
struct LeavingChild(Box<dyn GuardedChild>, Option<(PathBuf, Resists)>);

#[cfg(windows)]
impl GuardedChild for LeavingChild {
    fn take_stdout(&mut self) -> Box<dyn Read + Send> {
        self.0.take_stdout()
    }

    fn take_stderr(&mut self) -> Box<dyn Read + Send> {
        self.0.take_stderr()
    }

    fn killer(&self) -> KillHandle {
        self.0.killer()
    }

    fn wait(&mut self) -> io::Result<Option<i32>> {
        let waited = self.0.wait();
        if let Some((folder, resists)) = self.1.take() {
            fs::create_dir(&folder)?;
            fs::write(folder.join("left"), "left")?;
            resist(&folder, resists);
        }
        waited
    }
}

/// One session of `MENU_SCRIPT` on `d01`, run with a user's ordinary rights. With `resists` its program leaves the
/// folder `shut` with that list and one file.
#[cfg(windows)]
fn play_ordinary(m: &MenuRoot, session: &str, resists: Option<Resists>) -> Result<SessionEnd, SessionRefused> {
    let guard = Leaving(native_guard(), resists.map(|resists| (m.session_dir(session).join("shut"), resists)));
    let profile = profile();
    let req = request("d01", session, MENU_SCRIPT, &profile);
    as_ordinary_user(|| run_session_with(&m.rt, &guard, &|| false, &req, &V2_WAITS))
}

#[cfg(windows)]
#[test]
fn a_folder_that_denies_the_user_does_not_stop_the_next_launch() {
    let m = runtime_v2("session-v2-shut");
    m.add_disc("d01", None);
    let end = play_ordinary(&m, SESSION, Some(Resists::Listing)).unwrap();
    assert!(end.ran);
    assert!(!end.uncleaned, "the folder is gone");
    assert_eq!(end.folder, m.session_dir(SESSION));
    assert_eq!(files_in(&end.folder), REBUILT);
    assert!(play_ordinary(&m, "job/explorer-1/e002", None).unwrap().ran);
}

#[cfg(windows)]
#[test]
fn a_full_folder_without_an_owner_stops_the_next_launch() {
    let m = runtime_v2("session-v2-ownerless");
    m.add_disc("d01", None);
    let end = play_ordinary(&m, SESSION, Some(Resists::ListingOwnerless)).unwrap();
    assert!(end.ran && end.uncleaned);
    assert_eq!(fs::read_to_string(m.root().join("uncleaned.txt")).unwrap(), format!("{SESSION}\n"));
    assert_eq!(play_ordinary(&m, "job/explorer-1/e002", None), Err(SessionRefused::Unclean));
    assert_eq!(launches(&m), 1);
    // Emptied by hand, it goes by itself.
    fs::remove_file(m.session_dir(SESSION).join("shut/left")).unwrap();
    assert!(play_ordinary(&m, "job/explorer-1/e002", None).unwrap().ran);
    assert!(!m.session_dir(SESSION).exists() && !m.root().join("uncleaned.txt").exists());
}

#[test]
fn a_session_that_left_a_process_is_noted_and_not_rebuilt() {
    let m = v2_with("session-v2-left-noted", "left");
    let end = play_v2(&m).unwrap();
    assert!(end.ran && end.uncleaned);
    assert_eq!(end.folder, m.session_dir(SESSION));
    assert!(end.folder.join("fake-args.txt").is_file(), "the folder is as the session left it");
    assert!(!end.folder.join("launch.txt").exists());
    assert_eq!(fs::read_to_string(m.root().join("uncleaned.txt")).unwrap(), format!("{SESSION}\n"));
    the_next_runs(&m);
    assert!(!m.session_dir(SESSION).exists());
}

#[test]
fn a_failed_revoke_ran_and_its_folder_is_rebuilt() {
    let m = v2_with("session-v2-revoke", "revoke");
    let end = play_v2(&m).unwrap();
    assert!(end.ran && !end.uncleaned);
    assert!(end.line.as_ref().unwrap().revoke_failed);
    assert_eq!(files_in(&end.folder), REBUILT);
    assert!(fs::read_to_string(end.folder.join("launch.txt")).unwrap().contains(" revoke=failed"));
    the_next_runs(&m);
}

#[test]
fn a_session_ended_before_its_rebuild_is_deleted_by_the_next() {
    let m = runtime_v2("session-v2-cut-short");
    let folder = m.session_dir("j1/a/s1");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("left"), b"left").unwrap();
    fs::write(m.root().join("uncleaned.txt"), "j1/a/s1\n").unwrap();
    the_next_runs(&m);
    assert!(!folder.exists());
}

#[test]
fn a_session_is_noted_while_its_launcher_runs() {
    let m = v2_with("session-v2-noted", "hang");
    let (log, list) = (m.session_dir(SESSION).join("log.txt"), m.root().join("uncleaned.txt"));
    let noted = Mutex::new(String::new());
    // The cancel ends the hanging launcher once its log is there.
    let cancel = || {
        let started = fs::read(&log).is_ok_and(|text| text.ends_with(b"\n"));
        if started {
            *noted.lock().unwrap() = fs::read_to_string(&list).unwrap_or_default();
        }
        started
    };
    let profile = profile();
    let req = request("d01", SESSION, MENU_SCRIPT, &profile);
    let end = run_session_with(&m.rt, &*native_guard(), &cancel, &req, &V2_WAITS).unwrap();
    assert_eq!(end.cause, Cause::Killed);
    assert_eq!(*noted.lock().unwrap(), format!("{SESSION}\n"));
    assert_eq!(list.exists(), end.uncleaned);
}

#[test]
fn a_session_that_cannot_be_noted_is_refused() {
    let m = runtime_v2("session-v2-no-note");
    // A folder with a file in it stands where the list's temporary file is written.
    fs::create_dir_all(m.root().join("uncleaned.txt.lazymkv-tmp").join("x")).unwrap();
    assert_eq!(play_v2(&m), Err(SessionRefused::Name("the work folder could not be written")));
    assert_eq!(launches(&m), 0);
    assert!(!m.root().join("run").join("job").exists(), "nothing was made");
}

#[test]
fn a_test_builds_session_is_not_left_noted() {
    let m = v2_with("session-v2-test-build-note", "test-build");
    assert_eq!(play_v2(&m), Err(SessionRefused::TestBuild));
    assert!(!m.root().join("uncleaned.txt").exists());
}

#[test]
fn a_v2_session_folder_replaced_by_a_link_is_made_anew() {
    let m = v2_with("session-v2-link-folder", "link-folder");
    let end = play_v2(&m).unwrap();
    if end.exit == 77 {
        eprintln!("skipped: this system cannot make a link here");
        return;
    }
    assert!(end.replaced && !end.uncleaned);
    assert!(end.log.is_empty() && end.pictures.is_empty());
    assert!(fs::symlink_metadata(&end.folder).unwrap().is_dir());
    assert_eq!(files_in(&end.folder), ["launch.txt", "left-out.txt"]);
    assert!(m.session_dir(&format!("{SESSION}-moved")).join("a1.ppm").is_file(), "nothing went through the link");
}

#[cfg(unix)]
#[test]
fn a_first_session_of_two_names_is_noted_and_cleared() {
    use std::os::unix::fs::PermissionsExt;
    let m = v2_with("session-v2-two-names", "keep-out");
    let first = play_v2_as(&m, "d01", "job.first/s1").unwrap();
    let noted = fs::read_to_string(m.root().join("uncleaned.txt"));
    let state = m.session_dir("job.first/s1").join("state");
    fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(first.uncleaned);
    assert_eq!(noted.unwrap(), "job.first/s1\n");
    the_next_runs(&m);
    assert!(!m.session_dir("job.first/s1").exists());
}

#[test]
fn a_v1_session_folder_is_left_as_today() {
    for form in FORMS {
        let m = runtime("session-v1-left", form);
        // A v1 runtime does not read the list.
        fs::write(m.root().join("uncleaned.txt"), "job/other/e001\n").unwrap();
        let end = play_one(&m);
        assert!(end.ran && !end.uncleaned);
        assert!(end.folder.join("fake-args.txt").is_file(), "{form}");
        assert!(!end.folder.join("launch.txt").exists() && !m.root().join("kept").exists(), "{form}");
        assert_eq!(fs::read_to_string(m.root().join("uncleaned.txt")).unwrap(), "job/other/e001\n");
    }
}
