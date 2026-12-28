//! The stand-in menu runtime (agent mode step 4, pull request 2, Task 2): called as a launcher is called, it plays a
//! made-up menu and writes a log in the driver's line form, which `lazymkv_core::menu::log` must read. It also speaks
//! the launcher's three forms of a runtime file of the second form.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::menu::{menu_json, runtime_v2, MenuRoot, MENU_SCRIPT};

const SCRIPT: &str = "key DOWN\nkey ENTER 1 0\nuntil PLAYLIST 800 30000\nshot a1\nstate\n";

fn menu(result: &str, fault: Option<&str>) -> String {
    let fault = fault.map_or("null".to_string(), |f| format!("\"{f}\""));
    format!(
        r#"{{ "result": "{result}",
  "effects": {{ "": {{"playlist": 1, "audio": 1, "pg": 4095, "pg_on": 0}},
               "DOWN ENTER": {{"playlist": 800, "audio": 2, "pg": 3, "pg_on": 1}} }},
  "clock": 4.25, "frame": [16, 12], "fault": {fault} }}"#
    )
}

/// One made-up run: a disc folder with the menu, a session folder with the script, and the arguments of a launch.
struct Run {
    root: PathBuf,
    disc: PathBuf,
    session: PathBuf,
}

impl Run {
    fn new(menu_json: &str, script: &str) -> Run {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "lazymkv-fake-menu-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::SeqCst)
        ));
        let (disc, session) = (root.join("d01"), root.join("session"));
        fs::create_dir_all(&disc).unwrap();
        fs::create_dir_all(&session).unwrap();
        fs::write(disc.join("fake-menu.json"), menu_json).unwrap();
        fs::write(session.join("script.txt"), script).unwrap();
        Run { root, disc, session }
    }

    fn args(&self, leading: &[&str]) -> Vec<String> {
        let (disc, session) = (self.disc.to_str().unwrap(), self.session.to_str().unwrap());
        let script = self.session.join("script.txt");
        let mut args: Vec<String> = leading.iter().map(|a| a.to_string()).collect();
        args.extend([disc, session, "driver.exe", disc, session, script.to_str().unwrap()].map(String::from));
        let tail = "-maxsec 300 -persist persist -region A -country US -menulang eng -audiolang eng -pglang eng";
        args.extend(tail.split(' ').map(String::from));
        args
    }

    fn command(&self, args: &[String]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fake-menu-runtime"));
        command.args(args);
        command
    }

    fn start(&self, args: &[String]) -> Output {
        self.command(args).output().unwrap()
    }

    fn log(&self) -> lazymkv_core::menu::log::SessionLog {
        lazymkv_core::menu::log::parse(&fs::read(self.session.join("log.txt")).unwrap())
    }

    fn log_text(&self) -> String {
        fs::read_to_string(self.session.join("log.txt")).unwrap()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn last_line(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).lines().last().unwrap_or("").to_string()
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
    names.sort();
    names
}

#[test]
fn a_launch_plays_the_menu_and_writes_a_log_the_parser_reads() {
    let run = Run::new(&menu("last-line", None), SCRIPT);
    let output = run.start(&run.args(&[]));
    assert_eq!(output.status.code(), Some(0));
    let effect = lazymkv_core::menu::log::effect_of(&run.log()).unwrap();
    let shown = (effect.playlist.as_str(), effect.audio, effect.subtitle, effect.subtitle_shown);
    assert_eq!(shown, ("00800", Some(2), Some(3), true));
    assert!(fs::read(run.session.join("a1.ppm")).unwrap().starts_with(b"P6\n16 12\n255\n"));
    assert!(last_line(&output).starts_with("SBRUN rc=0 cause=exit "));
    assert_eq!(last_line(&output), "SBRUN rc=0 cause=exit seconds=1.0 peak_mb=1 left=0 switches=mitigations");
    assert!(run.session.join("stdout.txt").is_file());
}

#[test]
fn the_log_has_the_drivers_lines_in_order_with_a_second_per_script_line() {
    let run = Run::new(&menu("last-line", None), SCRIPT);
    run.start(&run.args(&[]));
    let log = run.log_text();
    let lines: Vec<&str> = log.lines().collect();
    assert!(lines[0].starts_with("[    0.000] menu_drive start: "), "{}", lines[0]);
    assert_eq!(lines[1], "[    1.000] SCRIPT 1: key DOWN");
    assert_eq!(lines[2], "[    1.000] KEY DOWN -> 0");
    assert!(lines.contains(&"[    2.000] KEY ENTER -> 0"));
    assert!(lines.iter().any(|l| l.starts_with("[    3.000] until PLAYLIST 800: HIT after 0.10s")));
    assert!(lines.iter().any(|l| l.starts_with("[    4.000] SHOT a1.ppm 16x12 nonblack=192 bbox=0,0-16,12 (argb")));
    assert!(lines.iter().any(|l| l.contains("PIC line 4 shot a1: FIRST hash=")));
    assert!(lines.iter().any(|l| l.contains("tell_time=4.250s") && l.contains("STATE(script) ")));
    assert!(lines[lines.len() - 2].contains("STATE(end) "));
    assert!(lines[lines.len() - 1].ends_with("] closed"));
    let ppm = fs::read(run.session.join("a1.ppm")).unwrap();
    assert_eq!(&ppm[ppm.len() - 3..], &[80, 0, 0], "two keys pressed: 40 * 2");
}

#[test]
fn a_shot_after_other_keys_is_a_changed_picture_and_after_none_a_same_one() {
    let script = "shot a0\nkey DOWN\nshot a1\nshot a2\nkeyshot ENTER a3\nstate\n";
    let run = Run::new(&menu("last-line", None), script);
    run.start(&run.args(&[]));
    let log = run.log_text();
    assert!(log.contains("PIC line 1 shot a0: FIRST hash="));
    assert!(log.contains("PIC line 3 shot a1: CHANGED hash="));
    assert!(log.contains("changed_area=0,0-16,12 (16x12, 192 px) since [line 1 shot a0]"));
    assert!(log.contains("PIC line 4 shot a2: SAME hash="));
    assert!(log.contains("PIC line 5 keyshot ENTER -> shot a3: CHANGED hash="));
    assert!(run.session.join("a3.ppm").is_file());
}

#[test]
fn the_effect_is_the_entry_of_the_keys_pressed_so_far_and_the_empty_entry_when_there_are_none() {
    let run = Run::new(&menu("last-line", None), "until PLAYLIST 1 5000\nstate\n");
    run.start(&run.args(&[]));
    let effect = lazymkv_core::menu::log::effect_of(&run.log()).unwrap();
    let shown = (effect.playlist.as_str(), effect.audio, effect.subtitle, effect.subtitle_shown);
    assert_eq!(shown, ("00001", Some(1), None, false));
    let timeout = Run::new(&menu("last-line", None), "key DOWN\nuntil PLAYLIST 800 5000\nstate\n");
    timeout.start(&timeout.args(&[]));
    let log = timeout.log_text();
    assert!(log.contains("until PLAYLIST 800: TIMEOUT after 5.00s"), "{log}");
}

#[test]
fn another_verb_gives_only_its_script_line_and_comments_and_blank_lines_are_skipped() {
    let run = Run::new(&menu("last-line", None), "# a comment\n\nwait 100\nmenu # trailing\n");
    run.start(&run.args(&[]));
    let log = run.log_text();
    assert!(log.contains("] SCRIPT 3: wait 100\n"));
    assert!(log.contains("] SCRIPT 4: menu\n"));
    assert_eq!(log.lines().filter(|l| l.contains("SCRIPT")).count(), 2);
}

#[test]
fn the_arguments_are_written_one_a_line_in_the_order_received() {
    let run = Run::new(&menu("last-line", None), SCRIPT);
    let args = run.args(&["--time-cap", "900", "--mitigations"]);
    let output = run.start(&args);
    assert_eq!(output.status.code(), Some(0));
    let written = fs::read_to_string(run.session.join("fake-args.txt")).unwrap();
    assert_eq!(written.lines().map(String::from).collect::<Vec<_>>(), args);
}

#[test]
fn the_exit_code_form_prints_one_line_of_its_own_and_exits_zero() {
    let run = Run::new(&menu("exit-code", None), SCRIPT);
    let output = run.start(&run.args(&[]));
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout).lines().count(), 1);
    assert!(!last_line(&output).starts_with("SBRUN"));
    assert!(run.session.join("log.txt").is_file());
}

#[test]
fn a_launch_that_is_not_in_the_launcher_form_is_refused_with_64_and_nothing_is_written() {
    let run = Run::new(&menu("last-line", None), SCRIPT);
    let good = run.args(&[]);
    let mut bad: Vec<Vec<String>> = vec![Vec::new(), good[..good.len() - 1].to_vec()];
    bad.push(run.args(&["--mitigations", "--mitigations"]));
    bad.push(run.args(&["--time-cap", "x"]));
    bad.push(run.args(&["--time-cap", "5", "--time-cap", "5"]));
    let changes = [(1, "other"), (3, "other"), (4, "other"), (5, "script.txt"), (6, "-maxsecs"), (8, "-persists")];
    for (index, value) in changes {
        let mut changed = good.clone();
        changed[index] = value.to_string();
        bad.push(changed);
    }
    let mut extra = good.clone();
    extra.push("-more".to_string());
    bad.push(extra);
    for args in bad {
        let output = run.start(&args);
        assert_eq!(output.status.code(), Some(64), "{args:?}");
        assert_eq!(files_in(&run.session), ["script.txt"], "{args:?}");
    }
    let both = run.start(&run.args(&["--mitigations", "--time-cap", "30"]));
    assert_eq!(both.status.code(), Some(0), "either order of the two options is a launch");
}

/// A run with the fault, in the last-line form.
fn faulty(fault: &str) -> (Run, Output) {
    let run = Run::new(&menu("last-line", Some(fault)), SCRIPT);
    let output = run.start(&run.args(&[]));
    (run, output)
}

#[test]
fn the_refuse_fault_writes_nothing_and_says_so_in_either_form() {
    let (run, output) = faulty("refuse");
    assert_eq!(output.status.code(), Some(64));
    assert!(last_line(&output).starts_with("SBRUN rc=64 cause=refused reason=space "), "{}", last_line(&output));
    assert_eq!(files_in(&run.session), ["script.txt"]);
    let run = Run::new(&menu("exit-code", Some("refuse")), SCRIPT);
    let output = run.start(&run.args(&[]));
    assert_eq!(output.status.code(), Some(64));
    assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), "sbrun: refused");
    assert_eq!(files_in(&run.session), ["script.txt"]);
}

#[test]
fn the_busy_fault_is_a_setup_failure_with_70() {
    let (_run, output) = faulty("busy");
    assert_eq!(output.status.code(), Some(70));
    assert!(last_line(&output).starts_with("SBRUN rc=70 cause=setup call=busy error=0 "), "{}", last_line(&output));
}

#[test]
fn the_jvm_fault_writes_the_first_line_only_and_exits_66() {
    let (run, output) = faulty("jvm");
    assert_eq!(output.status.code(), Some(66));
    assert!(last_line(&output).starts_with("SBRUN rc=66 cause=exit "));
    let log = run.log_text();
    assert_eq!(log.lines().count(), 1);
    assert!(log.contains("menu_drive start: "));
    assert!(!run.session.join("a1.ppm").exists());
}

#[test]
fn the_exit3_fault_writes_the_whole_log_and_exits_3() {
    let (run, output) = faulty("exit3");
    assert_eq!(output.status.code(), Some(3));
    assert!(last_line(&output).starts_with("SBRUN rc=3 cause=exit "));
    assert!(lazymkv_core::menu::log::effect_of(&run.log()).is_ok());
}

#[test]
fn the_no_line_fault_ends_without_a_last_line() {
    let (run, output) = faulty("no-line");
    assert_eq!(output.status.code(), Some(0));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("SBRUN"));
    assert!(lazymkv_core::menu::log::effect_of(&run.log()).is_ok());
}

#[test]
fn the_left_fault_says_a_process_was_left() {
    let (_run, output) = faulty("left");
    assert_eq!(output.status.code(), Some(0));
    assert!(last_line(&output).starts_with("SBRUN rc=0 cause=exit "));
    assert!(last_line(&output).contains(" left=1 "), "{}", last_line(&output));
}

#[test]
fn the_big_ppm_fault_writes_a_picture_whose_header_says_5000_by_5000() {
    let (run, output) = faulty("big-ppm");
    assert_eq!(output.status.code(), Some(0));
    assert!(fs::read(run.session.join("a1.ppm")).unwrap().starts_with(b"P6\n5000 5000\n255\n"));
}

#[test]
fn the_loud_fault_prints_9_mib_of_other_lines_before_the_last_line() {
    let (_run, output) = faulty("loud");
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.len() > 9 * 1024 * 1024);
    let text = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[..lines.len() - 1].iter().all(|l| l.is_ascii() && !l.starts_with("SBRUN")));
    assert!(lines[lines.len() - 1].starts_with("SBRUN rc=0 cause=exit "));
}

#[test]
fn the_hang_fault_writes_the_first_line_and_waits_until_it_is_killed() {
    let run = Run::new(&menu("last-line", Some("hang")), SCRIPT);
    let mut child = run.command(&run.args(&[])).stdout(Stdio::piped()).spawn().unwrap();
    let log = run.session.join("log.txt");
    let started = Instant::now();
    while fs::read_to_string(&log).map_or(true, |text| !text.ends_with('\n')) {
        assert!(started.elapsed() < Duration::from_secs(10), "the first line was not written");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(child.try_wait().unwrap().is_none(), "it must still be running");
    assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);
    child.kill().unwrap();
    let mut rest = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_to_string(&mut rest).unwrap();
    child.wait().unwrap();
    assert!(!rest.contains("SBRUN"));
}

#[test]
fn the_log_link_fault_makes_the_log_a_link_to_a_file_outside_the_session_folder() {
    let (run, output) = faulty("log-link");
    if output.status.code() == Some(77) {
        eprintln!("skipped: this system cannot make a symbolic link here");
        return;
    }
    assert_eq!(output.status.code(), Some(0));
    let log = run.session.join("log.txt");
    assert!(fs::symlink_metadata(&log).unwrap().file_type().is_symlink());
    let outside = PathBuf::from(format!("{}-outside.txt", run.session.display()));
    assert!(outside.is_file());
    assert!(fs::read_to_string(&log).unwrap().contains("menu_drive start: "));
    let mut lines = BufReader::new(fs::File::open(&outside).unwrap()).lines();
    assert!(lines.next().unwrap().unwrap().contains("menu_drive start: "));
}

#[test]
fn the_orphan_fault_returns_at_once_while_a_sleeper_keeps_its_output_open() {
    for result in ["last-line", "exit-code"] {
        let run = Run::new(&menu(result, Some("orphan")), SCRIPT);
        let out_file = run.root.join("stdout.txt");
        let mut child = run
            .command(&run.args(&[]))
            .stdout(fs::File::create(&out_file).unwrap())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let status = child.wait().unwrap();
        assert!(started.elapsed() < Duration::from_secs(10), "{result}: the program returns at once");
        assert_eq!(status.code(), Some(0), "{result}");
        assert!(lazymkv_core::menu::log::effect_of(&run.log()).is_ok(), "{result}");
        let printed = fs::read_to_string(&out_file).unwrap();
        if result == "last-line" {
            assert!(printed.contains("SBRUN rc=0 cause=exit "), "{printed}");
        } else {
            assert!(printed.contains("fake-menu-runtime: played "), "{printed}");
        }
        // The sleeper holds standard error open: no end of the stream comes within a second.
        let mut stderr = child.stderr.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut rest = Vec::new();
            let _ = stderr.read_to_end(&mut rest);
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(Duration::from_secs(1)).is_err(), "{result}: the sleeper keeps the stream open");
    }
}

/// The arguments of a launch in the second form, on the made-up runtime.
struct V2 {
    programs: PathBuf,
    work: PathBuf,
    java_home: PathBuf,
    disc: PathBuf,
    session: PathBuf,
    program: PathBuf,
}

impl V2 {
    /// A launch of disc `d01` in the session `job/name`, whose folder and script are made.
    fn new(m: &MenuRoot, name: &str) -> V2 {
        let session = m.session_dir(&format!("job/{name}"));
        fs::create_dir_all(&session).unwrap();
        fs::write(session.join("script.txt"), MENU_SCRIPT).unwrap();
        V2 {
            programs: m.rt.programs.clone(),
            work: m.root().to_path_buf(),
            java_home: m.places().unwrap().java_home,
            disc: m.root().join("disc").join("d01"),
            session,
            program: m.rt.path_of(&m.rt.driver),
        }
    }

    fn args(&self) -> Vec<String> {
        let text = |path: &Path| path.to_str().unwrap().to_string();
        let mut args = vec!["--time-cap".to_string(), "360".to_string()];
        for (option, folder) in
            [("--programs", &self.programs), ("--work", &self.work), ("--java-home", &self.java_home)]
        {
            args.extend([option.to_string(), text(folder)]);
        }
        let (disc, session) = (text(&self.disc), text(&self.session));
        args.extend([disc.clone(), session.clone(), text(&self.program), disc, session]);
        args.push(text(&self.session.join("script.txt")));
        let tail = "-maxsec 300 -persist persist -region A -country US -menulang eng -audiolang eng -pglang eng";
        args.extend(tail.split(' ').map(String::from));
        args
    }
}

/// Starts the runtime's launcher.
fn launch(m: &MenuRoot, args: &[String]) -> Output {
    Command::new(m.launcher()).args(args).output().unwrap()
}

/// The exit code and the whole standard output.
fn answer(output: &Output) -> (Option<i32>, String) {
    (output.status.code(), String::from_utf8_lossy(&output.stdout).into_owned())
}

/// One line and its exit code, as `answer` gives them.
fn said(code: i32, line: &str) -> (Option<i32>, String) {
    (Some(code), format!("{line}\n"))
}

fn set_up(m: &MenuRoot, form: &str) -> (Option<i32>, String) {
    answer(&launch(m, &[form.to_string(), "--work".to_string(), m.root().to_str().unwrap().to_string()]))
}

fn say(m: &MenuRoot, json: &str) {
    fs::write(m.root().join("fake-launch.json"), json).unwrap();
}

fn calls(m: &MenuRoot) -> Vec<String> {
    let text = fs::read_to_string(m.root().join("fake-launch-calls.txt")).unwrap();
    text.lines().map(String::from).collect()
}

const PLAYED: &str = "SBRUN rc=0 cause=exit seconds=1.0 peak_mb=1 left=0 station=new";

#[test]
fn the_v2_form_plays_the_made_up_menu() {
    let m = runtime_v2("fake-v2-play");
    let run = V2::new(&m, "s1");
    let args = run.args();
    assert_eq!(answer(&launch(&m, &args)), said(0, PLAYED));
    let written = fs::read_to_string(run.session.join("fake-args.txt")).unwrap();
    assert_eq!(written.lines().map(String::from).collect::<Vec<_>>(), args);
    let last = || fs::read_to_string(m.root().join("fake-launch-args.txt")).unwrap();
    assert_eq!(last(), written);
    for (option, folder) in [("--programs", &run.programs), ("--work", &run.work), ("--java-home", &run.java_home)] {
        assert!(written.contains(&format!("{option}\n{}\n", folder.display())), "{option}: {written}");
    }
    let log = lazymkv_core::menu::log::parse(&fs::read(run.session.join("log.txt")).unwrap());
    assert_eq!(lazymkv_core::menu::log::effect_of(&log).unwrap().playlist.as_str(), "00800");
    assert!(run.session.join("a1.ppm").is_file() && run.session.join("stdout.txt").is_file());

    // A session folder that is missing is made, and there is no script to play.
    let mut fresh = V2::new(&m, "s2");
    fresh.session = m.session_dir("job/s3");
    assert!(!fresh.session.exists());
    assert_eq!(answer(&launch(&m, &fresh.args())), said(0, PLAYED));
    assert!(fresh.session.join("fake-args.txt").is_file() && fresh.session.join("log.txt").is_file());
    assert_eq!(last().lines().map(String::from).collect::<Vec<_>>(), fresh.args(), "the last launch's");
    assert_eq!(calls(&m), ["launch", "launch"]);
}

#[test]
fn the_set_up_and_the_removal_answer_in_their_forms() {
    let m = runtime_v2("fake-v2-set-up");
    let ok = "SBRUN setup ok profile=1 removed_folder=0 removed_key=0 sid=S-1-15-2-1-2-3-4-5-6-7";
    assert_eq!(set_up(&m, "--setup"), said(0, ok));
    assert_eq!(set_up(&m, "--teardown"), said(0, "SBRUN teardown ok"));
    assert_eq!(calls(&m), ["setup", "teardown"]);
    let refused = "SBRUN setup failed call=CreateAppContainerProfile error=5";
    let test_build = "SBRUN setup failed call=test_build error=0 left_out=job";
    for (word, expected) in [
        ("ok", said(0, ok)),
        ("fail", said(70, refused)),
        ("garbage", said(0, "SBRUN setup done")),
        ("silent", (Some(0), String::new())),
        ("test-build", said(70, test_build)),
    ] {
        say(&m, &format!(r#"{{"setup": "{word}"}}"#));
        assert_eq!(set_up(&m, "--setup"), expected, "{word}");
    }
    say(&m, r#"{"teardown": "ok"}"#);
    assert_eq!(set_up(&m, "--teardown"), said(0, "SBRUN teardown ok"));
    say(&m, r#"{"teardown": "fail"}"#);
    assert_eq!(set_up(&m, "--teardown"), said(70, "SBRUN teardown failed call=walk_depth error=111"));
    say(&m, r#"{"busy_first": 1}"#);
    assert_eq!(set_up(&m, "--setup"), said(70, "SBRUN setup failed call=busy error=32"));

    fs::remove_dir_all(m.root()).unwrap();
    assert_eq!(set_up(&m, "--setup"), said(64, "SBRUN setup failed call=missing error=0"));
    assert_eq!(set_up(&m, "--teardown"), said(64, "SBRUN teardown failed call=missing error=0"));
    assert!(!m.root().exists(), "neither form makes the work folder");
    for (form, word) in [("--setup", "setup"), ("--teardown", "teardown")] {
        let line = format!("SBRUN {word} failed call=usage error=0");
        assert_eq!(answer(&launch(&m, &[form.to_string()])), said(64, &line));
    }
}

#[test]
fn busy_first_answers_busy_that_many_times() {
    let m = runtime_v2("fake-v2-busy");
    say(&m, r#"{"busy_first": 3}"#);
    let mut run = V2::new(&m, "s1");
    run.session = m.session_dir("job/s2");
    assert_eq!(set_up(&m, "--setup"), said(70, "SBRUN setup failed call=busy error=32"));
    assert_eq!(set_up(&m, "--teardown"), said(70, "SBRUN teardown failed call=busy error=32"));
    let busy = "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0";
    assert_eq!(answer(&launch(&m, &run.args())), said(70, busy));
    assert!(!run.session.exists(), "a busy launch makes nothing");
    assert_eq!(answer(&launch(&m, &run.args())), said(0, PLAYED));
    assert_eq!(calls(&m), ["setup", "teardown", "launch", "launch"]);
}

#[test]
fn a_folder_outside_its_place_is_refused_with_64() {
    let m = runtime_v2("fake-v2-folders");
    let good = V2::new(&m, "s1");
    let disc = m.root().join("disc");
    let sessions = m.root().join("run");
    let refused = |word: &str, change: &dyn Fn(&mut V2)| {
        let mut run = V2::new(&m, "s1");
        change(&mut run);
        let line = format!("SBRUN rc=64 cause=refused reason={word} seconds=0.0 peak_mb=0 left=0");
        assert_eq!(answer(&launch(&m, &run.args())), said(64, &line), "{:?}", run.args());
    };
    refused("outside", &|run| run.disc = disc.clone());
    refused("outside", &|run| run.disc = m.root().join("run").join("d01"));
    refused("outside", &|run| run.session = sessions.clone());
    refused("outside", &|run| run.session = disc.join("s1"));
    refused("dots", &|run| run.disc = disc.join("..").join("disc").join("d01"));
    refused("dots", &|run| run.session = sessions.join("..").join("disc").join("s1"));
    refused("deep", &|run| run.disc = disc.join("a").join("b").join("c").join("d"));
    refused("deep", &|run| run.session = sessions.join("job").join("f").join("s").join("t"));
    refused("program", &|run| run.program = run.programs.join("java").join("menu-drive.exe"));
    refused("program", &|run| run.program = run.programs.join("menu-drive"));
    refused("missing", &|run| run.disc = disc.join("d02"));
    refused("missing", &|run| run.session = sessions.join("other").join("s1"));
    refused("missing", &|run| run.java_home = m.scratch.0.join("no-java"));
    refused("missing", &|run| {
        run.programs = m.scratch.0.join("no-programs");
        run.program = run.programs.join("menu-drive.exe");
    });
    refused("program", &|run| run.program = run.programs.join("other.exe"));
    // The folder rules are answered before a busy answer that is due.
    say(&m, r#"{"busy_first": 1}"#);
    refused("missing", &|run| run.disc = disc.join("d02"));
    assert_eq!(set_up(&m, "--setup"), said(70, "SBRUN setup failed call=busy error=32"), "still due");
    assert_eq!(files_in(&good.session), ["script.txt"], "a refused launch writes nothing");
}

#[test]
fn the_options_of_the_v2_form_are_read_as_the_launcher_reads_them() {
    let m = runtime_v2("fake-v2-options");
    let run = V2::new(&m, "s1");
    let line = |word: &str| format!("SBRUN rc=64 cause=refused reason={word} seconds=0.0 peak_mb=0 left=0");
    let with = |lead: &[&str]| lead.iter().map(|a| a.to_string()).chain(run.args()).collect::<Vec<_>>();
    for lead in [
        ["--mitigations", "x"],
        ["--time-cap", "x"],
        ["--time-cap", "+5"],
        ["--time-cap", "0"],
        ["--time-cap", "86401"],
        ["--mem-cap-mb", "15"],
        ["--mem-cap-mb", "65537"],
        ["--write-cap-mb", "0"],
        ["--free-floor-mb", "1048577"],
        ["--commit-floor-mb", "0"],
    ] {
        assert_eq!(answer(&launch(&m, &with(&lead))), said(64, &line("option")), "{lead:?}");
    }
    let mut no_work = run.args();
    let at = no_work.iter().position(|a| a == "--work").unwrap();
    no_work.drain(at..at + 2);
    assert_eq!(answer(&launch(&m, &no_work)), said(64, &line("usage")));
    assert_eq!(files_in(&run.session), ["script.txt"]);
    // A repeated option's last value stands.
    let caps = ["--mem-cap-mb", "16", "--write-cap-mb", "1", "--free-floor-mb", "1", "--commit-floor-mb", "1"];
    let lead: Vec<&str> = ["--java-home", "nowhere"].into_iter().chain(caps).collect();
    assert_eq!(answer(&launch(&m, &with(&lead))), said(0, PLAYED));
}

/// One launch of disc `d01` with the fault.
fn faulty_v2(tag: &str, fault: &str) -> (MenuRoot, V2, Output) {
    let m = runtime_v2(tag);
    let path = m.root().join("disc").join("d01").join("fake-menu.json");
    fs::write(path, menu_json("last-line", Some(fault))).unwrap();
    let run = V2::new(&m, "s1");
    let output = launch(&m, &run.args());
    (m, run, output)
}

#[test]
fn the_v2_form_has_its_own_faults_and_keeps_the_others() {
    let end = "seconds=1.0 peak_mb=1 left=0";
    for (fault, code, line) in [
        ("test-build", 0, format!("SBRUN rc=0 cause=exit {end} left_out=job station=new")),
        (
            "left",
            70,
            "SBRUN rc=70 cause=setup call=job_not_empty error=1 seconds=1.0 peak_mb=1 left=1 program_rc=0 ran=1 \
             station=new"
                .to_string(),
        ),
        ("jvm", 66, format!("SBRUN rc=66 cause=exit {end} station=new")),
    ] {
        let (_m, _run, output) = faulty_v2(&format!("fake-v2-{fault}"), fault);
        assert_eq!(answer(&output), said(code, &line), "{fault}");
    }

    let (_m, run, output) = faulty_v2("fake-v2-revoke", "revoke");
    let line = "SBRUN rc=70 cause=setup call=walk_depth error=111 seconds=1.0 peak_mb=1 left=0 program_rc=0 ran=1 \
                revoke=failed station=new";
    assert_eq!(answer(&output), said(70, line));
    let log = lazymkv_core::menu::log::parse(&fs::read(run.session.join("log.txt")).unwrap());
    assert!(lazymkv_core::menu::log::effect_of(&log).is_ok());
    assert!(run.session.join("a1.ppm").is_file() && run.session.join("stdout.txt").is_file());

    let (_m, run, output) = faulty_v2("fake-v2-late", "late-setup");
    let line = "SBRUN rc=70 cause=setup call=CreateProcessAsUserW error=267 seconds=0.0 peak_mb=0 left=0 station=new";
    assert_eq!(answer(&output), said(70, line));
    assert!(run.session.join("log.txt").is_file());

    // A launch that ends before the program starts makes no session folder and writes nothing.
    for (fault, code, line) in [
        ("busy", 70, "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0"),
        ("refuse", 65, "SBRUN rc=65 cause=folders reason=space seconds=0.0 peak_mb=0 left=0"),
    ] {
        let (m, mut run, output) = faulty_v2(&format!("fake-v2-{fault}"), fault);
        assert_eq!(answer(&output), said(code, line), "{fault}");
        assert_eq!(files_in(&run.session), ["script.txt"], "{fault}");
        run.session = m.session_dir("job/s2");
        assert_eq!(answer(&launch(&m, &run.args())), said(code, line), "{fault}");
        assert!(!run.session.exists(), "{fault}");
    }

    let (_m, run, output) = faulty_v2("fake-v2-leave", "leave-files");
    assert_eq!(answer(&output), said(0, PLAYED));
    assert!(run.session.join("left-by-program.bin").is_file());
    assert!(run.session.join("state").join("deep").join("left-by-program.bin").is_file());
}

#[cfg(unix)]
#[test]
fn the_keep_out_fault_leaves_a_folder_that_cannot_be_deleted() {
    use std::os::unix::fs::PermissionsExt;
    let (_m, run, output) = faulty_v2("fake-v2-keep-out", "keep-out");
    assert_eq!(answer(&output), said(0, PLAYED));
    let state = run.session.join("state");
    let mode = fs::metadata(&state).unwrap().permissions().mode() & 0o777;
    let removed = fs::remove_dir_all(&run.session);
    // Given back first, so that the scratch folder can be removed whatever the assertions say.
    fs::set_permissions(&state, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(mode, 0o500);
    assert!(removed.is_err());
}
