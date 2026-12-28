//! The agent's one command (agent mode step 4, pull request 2, Task 5): `main_with` is called in the test's own
//! process on a made-up runtime whose launcher is the stand-in, as `lazymkv-menu play`, `check` and `status`. Every
//! script, label and picture here is made up.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::menu::{launcher_name, profile, runtime_v2, runtime_with, MenuRoot, MENU_SCRIPT};
use lazymkv_platform::native_guard;
use lazymkv_tools::menu_build::picture::read_png;
use lazymkv_tools::menu_build::CheckEntry;
use lazymkv_tools::menu_run::command::{
    bind_checker, bind_explorer, close_state, main_with, read_state, Binding, EXIT_FAILED, EXIT_OK, EXIT_REFUSED,
    EXIT_RUNTIME, EXIT_STOP, SCRIPT_MAX, STATE_FORM,
};
use lazymkv_tools::menu_run::runtime::{read_runtime, sha256_hex};
use serde_json::{json, Value};

/// A role bound on a made-up runtime: the runtime, the state file and the work folder.
struct Bound {
    m: MenuRoot,
    state: PathBuf,
    work: PathBuf,
}

impl Bound {
    /// The folder of the session `FOLDER/NAME` of the job `job`.
    fn session_dir(&self, session: &str) -> PathBuf {
        self.m.session_dir(&format!("job/{session}"))
    }

    /// Writes `bytes` as `work/NAME`, making its folders.
    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.work.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    fn used(&self) -> u32 {
        read_state(&self.state).unwrap().used
    }
}

fn binding(m: &MenuRoot, folder: &str, work: &Path) -> Binding {
    Binding {
        runtime: m.runtime_file.clone(),
        disc: "d01".to_string(),
        job: "job".to_string(),
        folder: folder.to_string(),
        work: work.to_path_buf(),
        profile: profile(),
        maxsec: 60,
        places: m.places(),
    }
}

/// An explorer of `cap` sessions on a runtime of the last-line form whose disc has `fault`, with `MENU_SCRIPT` as
/// `work/scripts/a.txt`.
fn explorer(tag: &str, fault: Option<&str>, cap: u32) -> Bound {
    let m = runtime_with(tag, "last-line", fault);
    let work = m.scratch.0.join("work");
    fs::create_dir_all(&work).unwrap();
    let state = m.state_file("explorer");
    bind_explorer(&state, &binding(&m, "explorer-1", &work), cap).unwrap();
    let bound = Bound { m, state, work };
    bound.write("scripts/a.txt", MENU_SCRIPT);
    bound
}

/// A checker of `cap` runs an id; each entry is an id, its stored script (written under `map/scripts/`) and its
/// label shot.
fn checker(tag: &str, fault: Option<&str>, cap: u32, entries: &[(&str, &[u8], Option<&str>)]) -> Bound {
    let m = runtime_with(tag, "last-line", fault);
    let work = m.scratch.0.join("work");
    fs::create_dir_all(&work).unwrap();
    let scripts = m.scratch.0.join("map").join("scripts");
    fs::create_dir_all(&scripts).unwrap();
    let mut stored = Vec::new();
    for (id, script, shot) in entries {
        let path = scripts.join(format!("{id}.txt"));
        fs::write(&path, script).unwrap();
        stored.push(CheckEntry { id: id.to_string(), script: path, label_shot: shot.map(String::from) });
    }
    let state = m.state_file("checker");
    bind_checker(&state, &binding(&m, "checker-1", &work), cap, &stored).unwrap();
    Bound { m, state, work }
}

/// The command with `args`, in this process: the exit code, standard output and standard error.
fn menu(state: &Path, args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = main_with(&args, Some(state), &*native_guard(), &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// The refusal as standard error has it.
fn refusal(reason: &str) -> (i32, String, String) {
    (EXIT_REFUSED, String::new(), format!("refused: {reason}\n"))
}

/// The state file as JSON.
fn state_json(state: &Path) -> Value {
    serde_json::from_slice(&fs::read(state).unwrap()).unwrap()
}

/// A script that takes the picture `b2` after one key, then enters and takes `a1`: the last shot before the last
/// ENTER is `b2`.
const TWO_SHOTS: &[u8] = b"key DOWN\nshot b2\nkey ENTER\nshot a1\nstate\n";

#[test]
fn play_runs_a_session_shows_its_lines_and_copies_its_pictures() {
    let b = explorer("command-play", None, 3);
    let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.lines().any(|l| l.contains("KEY ENTER -> 0")), "{out}");
    assert!(out.lines().any(|l| l.contains("STATE(script) title=1 playlist=00800")), "{out}");
    let last = out.lines().last().unwrap();
    assert!(last.starts_with("== session e001 exit 0 wall ") && last.ends_with("s pictures 1"), "{last}");
    assert!(b.work.join("shots/e001/a1.png").is_file() && b.work.join("shots/e001/a1_half.png").is_file());
    assert_eq!(read_png(&b.work.join("shots/e001/a1.png")).unwrap().width, 16);
    assert_eq!(read_png(&b.work.join("shots/e001/a1_half.png")).unwrap().width, 8);
    let view = read_state(&b.state).unwrap();
    assert_eq!((view.used, view.running, view.fault), (1, false, None));
    assert_eq!(fs::read(b.session_dir("explorer-1/e001").join("script.txt")).unwrap(), MENU_SCRIPT);
    // Every line of standard output but the last is a shown log line: plain ASCII only.
    assert!(out.bytes().all(|byte| byte == b'\n' || (0x20..=0x7e).contains(&byte)));
}

/// An explorer of one session on a runtime of the second form, with `MENU_SCRIPT` as `work/scripts/a.txt`.
fn explorer_v2(tag: &str) -> Bound {
    let m = runtime_v2(tag);
    let work = m.scratch.0.join("work");
    fs::create_dir_all(&work).unwrap();
    let state = m.state_file("explorer");
    bind_explorer(&state, &binding(&m, "explorer-1", &work), 1).unwrap();
    let bound = Bound { m, state, work };
    bound.write("scripts/a.txt", MENU_SCRIPT);
    bound
}

#[test]
fn play_runs_through_the_launcher_of_the_state() {
    let b = explorer_v2("command-v2-play");
    let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.lines().last().unwrap().ends_with("s pictures 1"), "{out}");
    assert!(b.work.join("shots/e001/a1.png").is_file());
    let text = fs::read_to_string(b.m.root().join("fake-launch-args.txt")).unwrap();
    let args: Vec<&str> = text.lines().collect();
    let places = b.m.places().unwrap();
    let programs = b.m.runtime_file.parent().unwrap();
    for (option, folder) in [("--programs", programs), ("--work", &places.work), ("--java-home", &places.java_home)] {
        let at = args.iter().position(|arg| *arg == option).unwrap_or_else(|| panic!("{option} in {args:?}"));
        assert_eq!(args[at + 1], folder.to_str().unwrap(), "{option}");
    }
}

#[test]
fn the_state_file_holds_its_21_keys() {
    let keys = [
        "cap", "checks", "closed", "disc", "entries", "fault", "folder", "form", "java_home", "job", "launcher",
        "maxsec", "menu_work", "names", "profile", "role", "running", "runtime", "runtime_sha", "used", "work",
    ];
    let v2 = explorer_v2("command-keys-v2");
    let v1 = explorer("command-keys-v1", None, 1);
    let places = v2.m.places().unwrap();
    let held = [("launcher", &places.launcher), ("java_home", &places.java_home), ("menu_work", &places.work)];
    for (b, is_v2) in [(&v2, true), (&v1, false)] {
        let state = state_json(&b.state);
        let mut found: Vec<&str> = state.as_object().unwrap().keys().map(String::as_str).collect();
        found.sort_unstable();
        assert_eq!(found, keys);
        assert_eq!(state["form"], json!("lazymkv menu command state v2"));
        for (key, path) in held {
            let expected = if is_v2 { json!(path.to_str().unwrap()) } else { Value::Null };
            assert_eq!(state[key], expected, "{key}");
        }
    }
}

#[test]
fn the_second_play_is_e002() {
    let b = explorer("command-second", None, 3);
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]).0, 0);
    let (code, out, _) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!(code, 0);
    assert!(out.lines().last().unwrap().starts_with("== session e002 exit 0 "), "{out}");
    assert!(b.session_dir("explorer-1/e002").is_dir() && b.work.join("shots/e002/a1.png").is_file());
    assert_eq!(b.used(), 2);
    assert_eq!(state_json(&b.state)["names"], json!({"e": 2}));
}

#[test]
fn play_at_the_cap_stops_with_75_and_runs_nothing() {
    let b = explorer("command-cap", None, 1);
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]).0, 0);
    let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!((code, out.as_str(), err.as_str()), (EXIT_STOP, "", "session stop reached\n"));
    assert!(!b.session_dir("explorer-1/e002").exists());
    assert_eq!(b.used(), 1);
}

#[test]
fn a_script_outside_the_work_folder_or_through_a_link_is_refused() {
    let b = explorer("command-outside", None, 3);
    let outside = b.m.scratch.0.join("outside.txt");
    fs::write(&outside, MENU_SCRIPT).unwrap();
    let inside = "the script must be a file inside the work folder";
    let outside_text = outside.to_str().unwrap();
    for given in ["../outside.txt", outside_text, "", ".", "scripts", "missing.txt", "scripts/../../outside.txt"] {
        let expected = if given == "scripts" {
            refusal("the script is not a plain file with one link")
        } else {
            refusal(inside)
        };
        assert_eq!(menu(&b.state, &["play", given]), expected, "{given:?}");
    }
    // An absolute path that lies inside is taken.
    let absolute = b.work.join("scripts").join("a.txt");
    assert_eq!(menu(&b.state, &["play", absolute.to_str().unwrap()]).0, 0);
    if link_file(&outside, &b.work.join("out-link.txt")) {
        assert_eq!(menu(&b.state, &["play", "out-link.txt"]), refusal(inside));
    }
    if link_file(&b.work.join("scripts/a.txt"), &b.work.join("in-link.txt")) {
        assert_eq!(menu(&b.state, &["play", "in-link.txt"]), refusal("the script is not a plain file with one link"));
    }
    if link_dir(&b.m.scratch.0, &b.work.join("up")) {
        assert_eq!(menu(&b.state, &["play", "up/outside.txt"]), refusal(inside));
    }
    let second = b.write("second.txt", MENU_SCRIPT);
    fs::hard_link(&second, b.m.scratch.0.join("second-link.txt")).unwrap();
    assert_eq!(menu(&b.state, &["play", "second.txt"]), refusal("the script is not a plain file with one link"));
    assert_eq!(b.used(), 1);
    assert!(!b.session_dir("explorer-1/e002").exists());
}

#[test]
fn a_script_of_65537_bytes_a_501_byte_line_a_64_byte_word_or_a_bad_shot_name_is_refused() {
    let b = explorer("command-limits", None, 10);
    // 131 lines of 499 bytes and their ends, and one of 35 bytes and its end: 65,536 bytes.
    let mut biggest = Vec::new();
    for _ in 0..131 {
        biggest.extend(vec![b'#'; 499]);
        biggest.push(b'\n');
    }
    biggest.extend(vec![b'#'; SCRIPT_MAX - biggest.len() - 1]);
    biggest.push(b'\n');
    assert_eq!(biggest.len(), SCRIPT_MAX);
    let mut too_big = biggest.clone();
    too_big.push(b'#');
    let long_line = [vec![b'#'; 500], b"\n".to_vec()].concat();
    let long_word = format!("key DOWN\nkey {}\n", "D".repeat(64));
    let cases: [(&[u8], &str); 7] = [
        (&too_big, "the script is larger than 64 KiB"),
        (&long_line, "line 1 of the script is longer than 500 bytes"),
        (long_word.as_bytes(), "line 2 of the script has a word longer than 63 bytes"),
        (b"key DOWN\nshot Label1\n", "line 2 of the script: a shot name must be a letter or two and a number"),
        (b"keyshot ENTER abc\n", "line 1 of the script: a shot name must be a letter or two and a number"),
        (b"shot\n", "line 1 of the script: a shot name must be a letter or two and a number"),
        (b"key DOWN\x1b[2J\n", "the script holds a character that is not printable ASCII"),
    ];
    for (bytes, reason) in cases {
        b.write("bad.txt", bytes);
        assert_eq!(menu(&b.state, &["play", "bad.txt"]), refusal(reason));
        assert_eq!(b.used(), 0, "{reason}");
    }
    assert!(!b.m.root().join("run").exists(), "a refusal runs nothing");
    // The bounds themselves are played.
    let at_most = format!("{}\nkey {}\nshot ab123\n", "#".repeat(499), "D".repeat(63));
    for bytes in [biggest.as_slice(), at_most.as_bytes()] {
        b.write("good.txt", bytes);
        assert_eq!(menu(&b.state, &["play", "good.txt"]).0, 0);
    }
    assert_eq!(b.used(), 2);
}

#[test]
fn an_extra_word_after_the_script_is_refused() {
    let b = explorer("command-extra", None, 3);
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt", "x"]), refusal("play takes one script and nothing else"));
    assert_eq!(menu(&b.state, &["play"]), refusal("play takes one script and nothing else"));
    assert_eq!(menu(&b.state, &["status", "x"]), refusal("status takes no argument"));
    assert_eq!(menu(&b.state, &["replay", "x"]), refusal("the verbs are play, check and status"));
    assert_eq!(menu(&b.state, &["PLAY", "scripts/a.txt"]), refusal("the verbs are play, check and status"));
    assert_eq!(b.used(), 0);
    let c = checker("command-extra-check", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    assert_eq!(menu(&c.state, &["check", "c001", "c001"]), refusal("check takes one id and nothing else"));
    assert_eq!(menu(&c.state, &["check"]), refusal("check takes one id and nothing else"));
    assert_eq!(c.used(), 0);
}

#[test]
fn a_picture_folder_that_exists_is_refused_and_runs_nothing() {
    let b = explorer("command-shots", None, 3);
    fs::create_dir_all(b.work.join("shots/e001")).unwrap();
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]), refusal("shots/e001 already exists"));
    assert!(!b.m.root().join("run").exists());
    assert_eq!(b.used(), 0);
    let c = checker("command-shots-check", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    fs::create_dir_all(c.work.join("shots")).unwrap();
    fs::write(c.work.join("shots/c001-1_half.png"), b"x").unwrap();
    assert_eq!(menu(&c.state, &["check", "c001"]), refusal("shots/c001-1.png already exists"));
    assert_eq!(c.used(), 0);
}

#[test]
fn a_session_folder_that_exists_is_refused_and_the_next_gets_a_new_name() {
    let b = explorer("command-exists", None, 3);
    fs::create_dir_all(b.session_dir("explorer-1/e001")).unwrap();
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]), refusal("session e001 already exists"));
    assert_eq!(b.used(), 0);
    let (code, out, _) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!(code, 0);
    assert!(out.lines().last().unwrap().starts_with("== session e002 "), "{out}");
    assert_eq!(b.used(), 1);
}

#[test]
fn check_runs_the_stored_script_and_gives_the_label_shots_frame() {
    let c = checker("command-check", None, 2, &[("c001", TWO_SHOTS, Some("a1")), ("c002", MENU_SCRIPT, None)]);
    let stored_script = c.m.scratch.0.join("map/scripts/c001.txt");
    let (code, out, err) = menu(&c.state, &["check", "c001"]);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "== check c001 run 1 exit 0 picture shots/c001-1.png\n", ""));
    assert_eq!(read_state(&c.state).unwrap().checks["c001"], ["v-c001-1"]);
    assert_eq!(c.used(), 1);
    let session = c.session_dir("checker-1/v-c001-1");
    assert_eq!(fs::read(session.join("script.txt")).unwrap(), fs::read(&stored_script).unwrap());
    // a1 was taken after two keys: its red is 80.
    let picture = read_png(&c.work.join("shots/c001-1.png")).unwrap();
    assert_eq!(picture, read_png(&session.join("a1.png")).unwrap());
    assert_eq!(&picture.rgb[..3], [80, 0, 0]);
    let half = read_png(&c.work.join("shots/c001-1_half.png")).unwrap();
    assert_eq!((half.width, half.height), (8, 6));
    // The second run of the id is run 2.
    let (code, out, _) = menu(&c.state, &["check", "c001"]);
    assert_eq!((code, out.as_str()), (0, "== check c001 run 2 exit 0 picture shots/c001-2.png\n"));
    assert_eq!(read_state(&c.state).unwrap().checks["c001"], ["v-c001-1", "v-c001-2"]);
}

#[test]
fn a_check_without_a_shot_takes_the_last_shot_before_the_last_enter() {
    let entries: [(&str, &[u8], Option<&str>); 3] =
        [("c001", TWO_SHOTS, None), ("play", TWO_SHOTS, None), ("c002", TWO_SHOTS, Some("a1"))];
    let c = checker("command-default", None, 2, &entries);
    assert_eq!(menu(&c.state, &["check", "c001"]).1, "== check c001 run 1 exit 0 picture shots/c001-1.png\n");
    // b2 was taken after one key: its red is 40.
    let picture = read_png(&c.work.join("shots/c001-1.png")).unwrap();
    assert_eq!(&picture.rgb[..3], [40, 0, 0]);
    // Play without a shot takes the default shot too; an entry with a shot takes its own.
    assert_eq!(menu(&c.state, &["check", "play"]).1, "== check play run 1 exit 0 picture shots/play-1.png\n");
    assert_eq!(&read_png(&c.work.join("shots/play-1.png")).unwrap().rgb[..3], [40, 0, 0]);
    assert_eq!(menu(&c.state, &["check", "c002"]).1, "== check c002 run 1 exit 0 picture shots/c002-1.png\n");
    assert_eq!(&read_png(&c.work.join("shots/c002-1.png")).unwrap().rgb[..3], [80, 0, 0]);
}

#[test]
fn a_play_entry_with_a_label_shot_takes_that_shots_frame() {
    let c = checker("command-play-shot", None, 2, &[("play", TWO_SHOTS, Some("a1"))]);
    assert_eq!(menu(&c.state, &["check", "play"]).1, "== check play run 1 exit 0 picture shots/play-1.png\n");
    // a1 was taken after two keys: its red is 80, not the default shot b2's 40.
    assert_eq!(&read_png(&c.work.join("shots/play-1.png")).unwrap().rgb[..3], [80, 0, 0]);
}

#[test]
fn an_unreadable_stored_script_counts_nothing_and_leaves_a_fault() {
    let c = checker("command-no-script", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    fs::remove_file(c.m.scratch.0.join("map/scripts/c001.txt")).unwrap();
    assert_eq!(menu(&c.state, &["check", "c001"]), refusal("the session could not be started"));
    let view = read_state(&c.state).unwrap();
    assert_eq!((view.used, view.checks.len(), view.running), (0, 0, false));
    assert_eq!(view.fault, Some("script unreadable".to_string()));
    assert!(!c.m.root().join("run").exists());
}

#[test]
fn a_check_with_no_frame_says_picture_none_and_still_counts() {
    let no_enter: &[u8] = b"key DOWN\nshot a1\nstate\n";
    let c = checker("command-none", None, 2, &[("c001", no_enter, None), ("c002", MENU_SCRIPT, Some("zz9"))]);
    assert_eq!(menu(&c.state, &["check", "c001"]), (0, "== check c001 run 1 exit 0 picture none\n".into(), "".into()));
    assert_eq!(menu(&c.state, &["check", "c002"]).1, "== check c002 run 1 exit 0 picture none\n");
    assert_eq!(c.used(), 2);
    assert!(!c.work.join("shots/c001-1.png").exists() && !c.work.join("shots/c002-1.png").exists());
}

#[test]
fn a_third_run_of_an_id_is_refused() {
    let c = checker("command-third", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    assert_eq!(menu(&c.state, &["check", "c001"]).0, 0);
    assert_eq!(menu(&c.state, &["check", "c001"]).0, 0);
    assert_eq!(menu(&c.state, &["check", "c001"]), refusal("c001 has been run 2 times already"));
    assert!(!c.session_dir("checker-1/v-c001-3").exists());
    assert_eq!(c.used(), 2);
    assert_eq!(menu(&c.state, &["status"]).1, "sessions used 2 of 2\n");
}

#[test]
fn an_id_that_is_not_on_the_list_is_refused() {
    let c = checker("command-not-listed", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    for id in ["c002", "play", "C001", "c001 ", "../c001", "\u{1b}[2J"] {
        assert_eq!(menu(&c.state, &["check", id]), refusal("not an id of this check"), "{id:?}");
    }
    assert_eq!(c.used(), 0);
    assert!(!c.m.root().join("run").exists());
}

#[test]
fn each_role_is_refused_the_others_verb() {
    let b = explorer("command-roles", None, 3);
    assert_eq!(menu(&b.state, &["check", "c001"]), refusal("check is not a verb of the explorer"));
    let c = checker("command-roles-check", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    fs::write(c.work.join("a.txt"), MENU_SCRIPT).unwrap();
    assert_eq!(menu(&c.state, &["play", "a.txt"]), refusal("play is not a verb of the checker"));
    assert_eq!((b.used(), c.used()), (0, 0));
}

#[test]
fn status_says_what_is_used() {
    let b = explorer("command-status", None, 150);
    assert_eq!(menu(&b.state, &["status"]), (0, "sessions used 0 of 150\n".into(), String::new()));
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]).0, 0);
    assert_eq!(menu(&b.state, &["status"]), (0, "sessions used 1 of 150\n".into(), String::new()));
    let entries: [(&str, &[u8], Option<&str>); 3] =
        [("c001", MENU_SCRIPT, None), ("c002", MENU_SCRIPT, None), ("play", MENU_SCRIPT, None)];
    let c = checker("command-status-check", None, 2, &entries);
    assert_eq!(menu(&c.state, &["status"]), (0, "sessions used 0 of 6\n".into(), String::new()));
}

#[test]
fn a_session_that_did_not_run_counts_nothing_and_leaves_a_fault() {
    let b = explorer("command-busy", Some("busy"), 3);
    let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!((code, out.as_str(), err.as_str()), (64, "", "refused: the session could not be started\n"));
    let view = read_state(&b.state).unwrap();
    assert_eq!((view.used, view.running, view.fault), (0, false, Some("setup 70".to_string())));
    assert!(!b.work.join("shots/e001").exists());
    let c = checker("command-busy-check", Some("jvm"), 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    assert_eq!(menu(&c.state, &["check", "c001"]), refusal("the session could not be started"));
    let view = read_state(&c.state).unwrap();
    assert_eq!((view.used, view.checks.len(), view.fault), (0, 0, Some("exit 66".to_string())));
    assert_eq!(state_json(&c.state)["names"], json!({"c001": 1}));
}

#[test]
fn the_play_after_one_that_did_not_run_gets_a_new_name() {
    let b = explorer("command-rename", Some("busy"), 3);
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]).0, 64);
    b.m.add_disc("d01", None);
    let (code, out, _) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!(code, 0);
    assert!(out.lines().last().unwrap().starts_with("== session e002 exit 0 "), "{out}");
    assert_eq!(b.used(), 1);
    // A clean session does not clear the fault.
    assert_eq!(read_state(&b.state).unwrap().fault, Some("setup 70".to_string()));
}

#[test]
fn a_refused_launch_leaves_the_fault_of_its_cause() {
    let b = explorer("command-refuse", Some("refuse"), 3);
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]), refusal("the session could not be started"));
    assert_eq!(read_state(&b.state).unwrap().fault, Some("refused 64".to_string()));
    assert_eq!(b.used(), 0);
}

#[test]
fn a_failed_driver_counts_and_exits_1() {
    let b = explorer("command-exit3", Some("exit3"), 3);
    let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!((code, err.as_str()), (EXIT_FAILED, ""));
    assert!(out.lines().last().unwrap().starts_with("== session e001 exit 3 wall "), "{out}");
    assert_eq!(b.used(), 1);
    assert_eq!(read_state(&b.state).unwrap().fault, None);
    let c = checker("command-exit3-check", Some("exit3"), 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    let (code, out, _) = menu(&c.state, &["check", "c001"]);
    assert_eq!((code, out.as_str()), (EXIT_FAILED, "== check c001 run 1 exit 3 picture shots/c001-1.png\n"));
}

#[test]
fn a_session_that_left_a_process_counts_and_leaves_a_fault() {
    let b = explorer("command-left", Some("left"), 3);
    let (code, out, _) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!(code, 0);
    assert!(out.lines().last().unwrap().starts_with("== session e001 exit 0 "), "{out}");
    let view = read_state(&b.state).unwrap();
    assert_eq!((view.used, view.fault), (1, Some("process left".to_string())));
}

#[test]
fn a_changed_runtime_stops_with_69_and_counts_nothing() {
    let b = explorer("command-changed", None, 3);
    fs::write(b.m.root().join("bin").join("menu_drive"), b"changed").unwrap();
    let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!((code, out.as_str(), err.as_str()), (EXIT_RUNTIME, "STOP: the menu runtime changed\n", ""));
    let view = read_state(&b.state).unwrap();
    assert_eq!((view.used, view.running), (0, false));
    // A-M3: the files are checked under the root's lock, so the lock's folder `ROOT/run` is made, but no job folder.
    assert!(!b.m.root().join("run").join("job").exists());
    let c = checker("command-changed-check", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    fs::write(&c.m.runtime_file, b"{}").unwrap();
    let stopped = (EXIT_RUNTIME, "STOP: the menu runtime changed\n".to_string(), String::new());
    assert_eq!(menu(&c.state, &["check", "c001"]), stopped);
    assert_eq!(c.used(), 0);
}

#[test]
fn a_runtime_file_changed_or_removed_after_the_bind_stops_with_69() {
    let stopped = (EXIT_RUNTIME, "STOP: the menu runtime changed\n".to_string(), String::new());
    let untouched = |b: &Bound| {
        let view = read_state(&b.state).unwrap();
        assert_eq!((view.used, view.running), (0, false));
        assert!(!b.m.root().join("run").exists());
    };
    // One byte more, still a valid runtime file.
    let b = explorer("command-pin-byte", None, 3);
    let mut bytes = fs::read(&b.m.runtime_file).unwrap();
    bytes.push(b' ');
    fs::write(&b.m.runtime_file, &bytes).unwrap();
    assert!(read_runtime(&b.m.runtime_file, None).is_ok());
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]), stopped);
    untouched(&b);
    // A valid runtime file that names another launcher, whose hash is right.
    let b = explorer("command-pin-other", None, 3);
    let other = b.m.root().join("bin").join("other");
    fs::copy(b.m.root().join(launcher_name()), &other).unwrap();
    let mut value: Value = serde_json::from_slice(&fs::read(&b.m.runtime_file).unwrap()).unwrap();
    value["launcher"] = json!("bin/other");
    value["files"]["bin/other"] = json!(sha256_hex(&fs::read(&other).unwrap()));
    fs::write(&b.m.runtime_file, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(read_runtime(&b.m.runtime_file, None).is_ok());
    assert_eq!(menu(&b.state, &["play", "scripts/a.txt"]), stopped);
    untouched(&b);
    // A runtime file removed.
    let c = checker("command-pin-gone", None, 2, &[("c001", MENU_SCRIPT, Some("a1"))]);
    fs::remove_file(&c.m.runtime_file).unwrap();
    assert_eq!(menu(&c.state, &["check", "c001"]), stopped);
    untouched(&c);
    // Status needs no runtime file.
    assert_eq!(menu(&c.state, &["status"]), (0, "sessions used 0 of 2\n".to_string(), String::new()));
}

#[test]
fn a_state_whose_runtime_hash_is_not_64_hex_characters_is_not_bound() {
    let b = explorer("command-pin-form", None, 3);
    let not_bound = (EXIT_REFUSED, String::new(), "lazymkv-menu: not bound to a job\n".to_string());
    let good = state_json(&b.state);
    for bad in [json!("abc"), json!(good["runtime_sha"].as_str().unwrap().to_uppercase()), json!(null), json!(1)] {
        let mut changed = good.clone();
        changed["runtime_sha"] = bad.clone();
        fs::write(&b.state, serde_json::to_vec(&changed).unwrap()).unwrap();
        assert_eq!(menu(&b.state, &["status"]), not_bound, "{bad}");
    }
    let mut missing = good.clone();
    missing.as_object_mut().unwrap().remove("runtime_sha");
    fs::write(&b.state, serde_json::to_vec(&missing).unwrap()).unwrap();
    assert_eq!(menu(&b.state, &["status"]), not_bound);
}

#[test]
fn a_bind_with_a_runtime_file_that_does_not_read_is_refused() {
    let m = runtime_with("command-pin-bind", "last-line", None);
    let work = m.scratch.0.join("work");
    fs::create_dir_all(&work).unwrap();
    let state = m.state_file("explorer");
    let absent = Binding { runtime: m.scratch.0.join("absent.json"), ..binding(&m, "explorer-1", &work) };
    assert_eq!(bind_explorer(&state, &absent, 3), Err("the runtime file does not read".to_string()));
    assert!(!state.exists());
}

#[test]
fn a_closed_state_refuses_every_verb() {
    let b = explorer("command-closed", None, 3);
    close_state(&b.state).unwrap();
    for args in [["status"].as_slice(), &["play", "scripts/a.txt"], &["check", "c001"], &["other"]] {
        assert_eq!(menu(&b.state, args), refusal("the state is closed"), "{args:?}");
    }
    assert!(!b.m.root().join("run").exists());
    assert!(read_state(&b.state).unwrap().closed);
}

#[test]
fn no_state_or_a_state_of_another_form_is_not_bound() {
    let not_bound = (EXIT_REFUSED, String::new(), "lazymkv-menu: not bound to a job\n".to_string());
    let call = |state: Option<&Path>, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = main_with(&args, state, &*native_guard(), &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    };
    assert_eq!(call(None, &["status"]), not_bound);
    let usage = "usage: lazymkv-menu play SCRIPT | lazymkv-menu check ID | lazymkv-menu status\n";
    assert_eq!(call(None, &[]), (EXIT_REFUSED, String::new(), usage.to_string()));
    let b = explorer("command-unbound", None, 3);
    assert_eq!(call(Some(&b.m.scratch.0.join("absent.json")), &["status"]), not_bound);
    assert_eq!(call(Some(&b.work), &["status"]), not_bound);
    let mut other = state_json(&b.state);
    assert_eq!(other["form"], json!(STATE_FORM));
    other["form"] = json!("lazymkv menu command state v3");
    fs::write(&b.state, serde_json::to_vec(&other).unwrap()).unwrap();
    assert_eq!(call(Some(&b.state), &["play", "scripts/a.txt"]), not_bound);
    fs::write(&b.state, b"not json").unwrap();
    assert_eq!(call(Some(&b.state), &["status"]), not_bound);
    // A link to a state that reads is not followed.
    let good = explorer("command-unbound-link", None, 3);
    assert_eq!(call(Some(&good.state), &["status"]).0, 0);
    if link_file(&good.state, &good.m.scratch.0.join("link.json")) {
        assert_eq!(call(Some(&good.m.scratch.0.join("link.json")), &["status"]), not_bound);
    }
    assert!(!b.m.root().join("run").exists());
}

#[test]
fn a_mark_left_by_a_killed_command_makes_the_next_one_wait() {
    let b = explorer("command-mark", None, 3);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let mut marked = state_json(&b.state);
    marked["running"] = json!({"session": "e001", "until": now + 60});
    marked["used"] = json!(1);
    marked["names"] = json!({"e": 1});
    fs::write(&b.state, serde_json::to_vec(&marked).unwrap()).unwrap();
    assert!(read_state(&b.state).unwrap().running);
    // Status answers under a mark a minute ahead, with no waiting line, far before the mark's time.
    let started = Instant::now();
    assert_eq!(menu(&b.state, &["status"]), (0, "sessions used 1 of 3\n".to_string(), String::new()));
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(read_state(&b.state).unwrap().running, "status leaves the mark");
    marked["running"] = json!({"session": "e001", "until": now + 2});
    fs::write(&b.state, serde_json::to_vec(&marked).unwrap()).unwrap();
    let started = Instant::now();
    let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert!(started.elapsed() >= Duration::from_millis(900), "{:?}", started.elapsed());
    assert_eq!(code, 0);
    assert!(err.starts_with("waiting ") && err.ends_with(" s for an earlier session to end\n"), "{err}");
    assert_eq!(err.lines().count(), 1);
    assert!(out.lines().last().unwrap().starts_with("== session e002 "), "{out}");
    let view = read_state(&b.state).unwrap();
    assert_eq!((view.used, view.running), (2, false));
    // A mark whose time is over is cleared without a wait.
    let mut over = state_json(&b.state);
    over["running"] = json!({"session": "e002", "until": now - 10});
    fs::write(&b.state, serde_json::to_vec(&over).unwrap()).unwrap();
    let (code, _, err) = menu(&b.state, &["play", "scripts/a.txt"]);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(read_state(&b.state).unwrap().used, 3);
}

#[test]
fn the_state_file_is_written_new_and_never_over_another() {
    let b = explorer("command-new", None, 3);
    let before = fs::read(&b.state).unwrap();
    let again = binding(&b.m, "explorer-2", &b.work);
    assert!(bind_explorer(&b.state, &again, 5).is_err());
    let entry = CheckEntry { id: "c001".into(), script: b.work.join("scripts/a.txt"), label_shot: None };
    assert!(bind_checker(&b.state, &again, 2, &[entry]).is_err());
    assert_eq!(fs::read(&b.state).unwrap(), before);
    assert_eq!(state_json(&b.state)["folder"], json!("explorer-1"));
}

#[test]
fn a_session_of_more_than_2000_shown_lines_prints_the_first_and_last_1000_and_one_fixed_line() {
    // FW-3, through the command: each `key` of the script is one shown log line.
    let b = explorer("command-many-lines", None, 3);
    let keys = 2500;
    b.write("scripts/many.txt", "key DOWN\n".repeat(keys).as_bytes());
    let (code, out, err) = menu(&b.state, &["play", "scripts/many.txt"]);
    assert_eq!((code, err.as_str()), (0, ""), "{}", out.lines().last().unwrap_or(""));
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines.last().unwrap().starts_with("== session e001 exit 0 "), "{:?}", lines.last());
    let shown = &lines[..lines.len() - 1];
    assert_eq!(shown.len(), 2001);
    let fixed: Vec<usize> = (0..shown.len()).filter(|at| shown[*at].starts_with("... ")).collect();
    assert_eq!(fixed, [1000]);
    let count: usize = shown[1000].trim_start_matches("... ").trim_end_matches(" lines not shown ...").parse().unwrap();
    assert!(count >= keys - 2000, "{}", shown[1000]);
    assert!(shown.iter().all(|line| line.len() <= 260));
}

#[cfg(unix)]
#[test]
fn a_shots_folder_that_is_a_link_gets_nothing_written_by_play_or_check() {
    // B-M9, D-M4: `shots` as a link, to a folder or to nothing, is not followed; the session still counts.
    for dangling in [false, true] {
        let b = explorer(&format!("command-shots-link-{dangling}"), None, 3);
        let elsewhere = b.m.scratch.0.join("elsewhere");
        if !dangling {
            fs::create_dir_all(&elsewhere).unwrap();
        }
        assert!(link_dir(&elsewhere, &b.work.join("shots")));
        let (code, out, err) = menu(&b.state, &["play", "scripts/a.txt"]);
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        assert!(out.lines().last().unwrap().ends_with(" pictures 0"), "{out}");
        assert_eq!(b.used(), 1);
        if dangling {
            assert!(!elsewhere.exists(), "nothing is made through a dangling link");
        } else {
            assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0, "nothing is written through the link");
        }
    }
    let c = checker("command-shots-link-check", None, 2, &[("c001", MENU_SCRIPT, None)]);
    let elsewhere = c.m.scratch.0.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    assert!(link_dir(&elsewhere, &c.work.join("shots")));
    let (code, out, err) = menu(&c.state, &["check", "c001"]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert_eq!(out, "== check c001 run 1 exit 0 picture none\n");
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0, "nothing is written through the link");
}

#[test]
fn the_exit_codes_are_the_trials() {
    assert_eq!((EXIT_OK, EXIT_FAILED, EXIT_REFUSED, EXIT_RUNTIME, EXIT_STOP), (0, 1, 64, 69, 75));
}

/// Makes `link` a link to the file `target`; false where the system does not allow it.
fn link_file(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    made.is_ok()
}

/// Makes `link` a link to the folder `target`; false where the system does not allow it.
fn link_dir(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_dir(target, link);
    made.is_ok()
}
