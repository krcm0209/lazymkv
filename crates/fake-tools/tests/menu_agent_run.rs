//! One disc's run (agent mode step 5, Task 8): `run_disc` on a made-up runtime whose launcher is the stand-in, with
//! the stand-in agent `fake-agent` playing a made-up plan for each role, `fake-menu-command` bound as `lazymkv-menu`
//! and the stand-in tool `fake-tool` as the text recognition worker with canned lines. The made-up menu has Play and
//! two audio choices of one stream, one labelled with a role word. Every plan, script, label and reading here is made
//! up.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::menu::{profile, runtime, runtime_v2, MenuRoot};
use lazymkv_core::ipc::OutputStream;
use lazymkv_core::menu::answer::ANSWER_FORM;
use lazymkv_core::menu::settle::entry_by_id;
use lazymkv_core::settings::Settings;
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::StdProcessGuard;
use lazymkv_tools::menu_agent::command::AgentCommands;
use lazymkv_tools::menu_agent::run::{run_disc, run_disc_with, RunEnd, RunLimits, RunPlan};
use lazymkv_tools::menu_build::load_map;
use lazymkv_tools::menu_run::command::STATE_FILE;
use lazymkv_tools::{CancelToken, Limits, ToolCtx};
use serde_json::{json, Value};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
const NOW: u64 = 1_790_000_000;

/// The role choice's made-up label and the other choice's.
const LABEL: &str = "Zebra commentary";
const OTHER_LABEL: &str = "Zebra stereo";
/// A made-up reading that does not agree with the label.
const ODD_READING: &str = "Quagga";
/// The made-up version of Java a run on a runtime of the second form is given.
const JAVA_VERSION: &str = "1.8.0_471";
/// The made-up section of both choices.
const SECTION: &str = "Audio";

/// The canned scenario of the worker: the file after `--out` is a copy of `canned.txt`.
const WRITES_CANNED: &str =
    r#"{"responses":[{"args_contain":["frame"],"creates":[{"arg_after":"--out","copy_from":"canned.txt"}]}]}"#;

/// A script of the made-up menu: the keys, then playlist 800 awaited, the picture `shot` and a state line.
fn script(keys: &[&str], shot: &str) -> String {
    let keys: String = keys.iter().map(|key| format!("key {key}\n")).collect();
    format!("{keys}until PLAYLIST 800 30000\nshot {shot}\nstate\n")
}

/// The made-up menu: `ENTER` plays with audio 1; `DOWN ENTER` and `DOWN DOWN ENTER` play with audio 2. `fault` goes
/// wrong in every session, or only in a session whose folder's last two names, `ROLE/SESSION`, hold `fault_in`.
fn menu(fault: Option<&str>, fault_in: Option<&str>) -> String {
    json!({
        "result": "last-line",
        "effects": {
            "": {"playlist": 1, "audio": 1, "pg": 4095, "pg_on": 0},
            "ENTER": {"playlist": 800, "audio": 1, "pg": 4095, "pg_on": 0},
            "DOWN ENTER": {"playlist": 800, "audio": 2, "pg": 4095, "pg_on": 0},
            "DOWN DOWN ENTER": {"playlist": 800, "audio": 2, "pg": 4095, "pg_on": 0},
        },
        "clock": 4.25,
        "frame": [16, 12],
        "fault": fault,
        "fault_in": fault_in,
    })
    .to_string()
}

fn claim(label: &str, session: &str, shot: &str) -> Value {
    json!({"section": SECTION, "label": label, "kind": "audio", "surface": "main", "applies": "at-play",
           "session": session, "label_shot": shot})
}

/// The explorer's plan: the start, Play and the two choices, each its own session, then the answer.
fn explorer_plan(labels: [&str; 2], shot: &str) -> Value {
    json!({
        "files": {
            "scripts/s01.txt": "state\n",
            "scripts/s02.txt": script(&["ENTER"], shot),
            "scripts/s03.txt": script(&["DOWN", "ENTER"], shot),
            "scripts/s04.txt": script(&["DOWN", "DOWN", "ENTER"], shot),
        },
        "commands": [
            ["lazymkv-menu", "play", "scripts/s01.txt"], ["lazymkv-menu", "play", "scripts/s02.txt"],
            ["lazymkv-menu", "play", "scripts/s03.txt"], ["lazymkv-menu", "play", "scripts/s04.txt"],
        ],
        "answer": {
            "form": ANSWER_FORM, "role": "explorer",
            "start": {"session": "e001", "passed": [], "seconds_to_menu": null},
            "play": {"label": "PLAY", "session": "e002"},
            "choices": [claim(labels[0], "e003", shot), claim(labels[1], "e004", shot)],
            "not_mapped": [], "quirks": [], "blocker": ""
        },
    })
}

fn check_row(id: &str, reading: &str) -> Value {
    json!({"id": id, "highlights": "one", "printed": "text", "heading": SECTION, "reading": reading})
}

/// The checker's plan: one check of each choice, then the answer with `reading` for c001.
fn checker_plan(reading: &str) -> Value {
    json!({
        "commands": [["lazymkv-menu", "check", "c001"], ["lazymkv-menu", "check", "c002"]],
        "answer": {"form": ANSWER_FORM, "role": "checker",
                   "checks": [check_row("c001", reading), check_row("c002", OTHER_LABEL)]},
    })
}

fn reader_plan() -> Value {
    json!({
        "answer": {"form": ANSWER_FORM, "role": "reader",
                   "readings": [{"id": "c001", "printed": "text", "heading": SECTION, "reading": LABEL}]},
    })
}

/// A made-up disc: the runtime (its disc `d01` holds the made-up menu), a copy of `fake-agent`, the worker in its own
/// folder, the run folder (with a space in its path, not made), and the three plans and the limits of the run.
struct Disc {
    m: MenuRoot,
    agent: PathBuf,
    worker: PathBuf,
    run: PathBuf,
    explorer: Value,
    checker: Value,
    reader: Value,
    limits: RunLimits,
    keep_sessions: bool,
}

fn disc(tag: &str) -> Disc {
    disc_with(tag, None)
}

fn disc_with(tag: &str, fault: Option<&str>) -> Disc {
    disc_faulted(tag, fault, None)
}

/// A made-up disc whose `fault` goes wrong only in a session whose folder's last two names hold `fault_in`, when given.
fn disc_faulted(tag: &str, fault: Option<&str>, fault_in: Option<&str>) -> Disc {
    disc_on(runtime(tag, "last-line"), fault, fault_in)
}

/// The made-up disc of `disc_faulted` on the made-up runtime `m`, of either form.
fn disc_on(m: MenuRoot, fault: Option<&str>, fault_in: Option<&str>) -> Disc {
    fs::write(m.root().join("disc/d01/fake-menu.json"), menu(fault, fault_in)).unwrap();
    let agent = m.scratch.0.join(format!("fake-agent{EXE}"));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-agent"), &agent);
    let tools = m.scratch.0.join("worker");
    fs::create_dir_all(&tools).unwrap();
    let worker = tools.join(format!("lazymkv-ocr{EXE}"));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-tool"), &worker);
    fs::write(tools.join("lazymkv-ocr.json"), WRITES_CANNED).unwrap();
    let canned = json!({"file": "x", "luma": [LABEL], "inverted": []});
    fs::write(tools.join("canned.txt"), format!("{canned}\n")).unwrap();
    let run = m.scratch.0.join("a run folder");
    let limits = RunLimits {
        explorer: Duration::from_secs(60),
        checker: Duration::from_secs(60),
        reader: Duration::from_secs(60),
        disc: Duration::from_secs(600),
        ..RunLimits::default()
    };
    Disc {
        m,
        agent,
        worker,
        run,
        explorer: explorer_plan([LABEL, OTHER_LABEL], "a1"),
        checker: checker_plan(LABEL),
        reader: reader_plan(),
        limits,
        keep_sessions: false,
    }
}

impl Disc {
    /// The command `fake-agent PLAN {brief} {work}` of each role, its plan written beside the agent.
    fn commands(&self) -> AgentCommands {
        let command = |name: &str, plan: &Value| {
            let file = self.m.scratch.0.join(format!("plan-{name}.json"));
            fs::write(&file, plan.to_string()).unwrap();
            let path = |path: &Path| path.to_str().unwrap().to_string();
            vec![path(&self.agent), path(&file), "{brief}".to_string(), "{work}".to_string()]
        };
        AgentCommands {
            explorer: command("explorer", &self.explorer),
            checker: Some(command("checker", &self.checker)),
            reader: Some(command("reader", &self.reader)),
        }
    }

    fn run(&self) -> (RunEnd, Vec<String>) {
        self.run_with(&self.commands(), CancelToken::default(), None)
    }

    /// Runs the disc with `commands`, the cancel `cancel` and, when given, the disc's clock `clock`.
    fn run_with(
        &self,
        commands: &AgentCommands,
        cancel: CancelToken,
        clock: Option<&dyn Fn() -> Duration>,
    ) -> (RunEnd, Vec<String>) {
        self.run_at(&self.run, commands, cancel, clock)
    }

    /// `run_with` in the run folder `run`.
    fn run_at(
        &self,
        run: &Path,
        commands: &AgentCommands,
        cancel: CancelToken,
        clock: Option<&dyn Fn() -> Duration>,
    ) -> (RunEnd, Vec<String>) {
        let host = FakeHost::new("2026-12-15", NOW);
        let limits = Limits::from_settings(&Settings::default());
        let ctx = ToolCtx {
            guard: &StdProcessGuard,
            host: &host,
            limits: &limits,
            cancel,
            on_output: &|_: OutputStream, _: &str| {},
            on_progress: &|_: f64| {},
        };
        let program = Path::new(env!("CARGO_BIN_EXE_fake-menu-command"));
        let places = self.m.places();
        let plan = RunPlan {
            run,
            runtime: &self.m.runtime_file,
            places: places.as_ref(),
            java_version: places.as_ref().map(|_| JAVA_VERSION),
            disc: "d01",
            job: "job1",
            slug: "made-up-1",
            disc_id_sha1: None,
            listing_sig: None,
            date: "2026-12-15",
            profile: profile(),
            commands,
            program,
            worker: &self.worker,
            limits: self.limits.clone(),
            keep_sessions: self.keep_sessions,
            env: &[],
        };
        let mut lines = Vec::new();
        let end = match clock {
            Some(clock) => run_disc_with(&ctx, &plan, &mut |line| lines.push(line.to_string()), clock),
            None => run_disc(&ctx, &plan, &mut |line| lines.push(line.to_string())),
        };
        (end, lines)
    }

    fn job(&self) -> PathBuf {
        self.m.root().join("run/job1")
    }

    fn record(&self) -> Value {
        run_json(&self.run)
    }

    fn map(&self) -> Value {
        load_map(&self.run.join("map")).unwrap()
    }
}

fn run_json(run: &Path) -> Value {
    serde_json::from_slice(&fs::read(run.join("run.json")).unwrap()).unwrap()
}

fn level(map: &Value, id: &str) -> String {
    entry_by_id(map, id).unwrap()["check"]["level"].as_str().unwrap().to_string()
}

fn command_file_name() -> String {
    format!("lazymkv-menu{EXE}")
}

/// The state file a role was bound with, read as JSON.
fn state(run: &Path, role: &str) -> Value {
    serde_json::from_slice(&fs::read(run.join(role).join("cmd").join(STATE_FILE)).unwrap()).unwrap()
}

fn outcome(end: &RunEnd) -> (bool, &str, &str) {
    (end.ok, end.stage, end.reason.as_str())
}

#[test]
fn a_whole_run_on_a_made_up_menu_ends_with_a_replayed_map() {
    let d = disc("run-whole");
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (true, "finish", "done"), "{lines:?}");
    let run = &d.run;
    let map = d.map();
    assert_eq!([level(&map, "play"), level(&map, "c001")], ["replayed", "replayed"]);
    assert_eq!(map["made"]["by"], "agent-explorer");
    assert_eq!((map["made"].get("libbluray"), map["made"].get("java")), (Some(&Value::Null), Some(&Value::Null)));
    assert_eq!(map["made"]["profile"]["menu_lang"], "eng");
    let made = (map["made"]["checked_by"].as_str(), map["made"]["date"].as_str());
    assert_eq!(made, (Some("agent-checker"), Some("2026-12-15")));
    assert_eq!(map["made"]["driver_sha256"].as_str(), d.m.rt.files.get("bin/menu_drive").map(String::as_str));
    let record = d.record();
    assert_eq!((record["status"].as_str(), record["sessions_removed"].as_bool()), (Some("ok"), Some(true)));
    assert_eq!(record["logs_kept"].as_bool(), Some(true));
    assert!(!d.m.rt.work.join("run/job1").exists());
    assert!(run.join("sessions/explorer-1/e001/log.txt").is_file());
    assert!(run.join("sessions/play/v-play-1/log.txt").is_file());
    assert!(run.join("sessions/checker-1/v-c001-1/log.txt").is_file());
    assert!(run.join("sessions/replay-1/c001-3/log.txt").is_file());
    assert!(!run.join("explorer/cmd").join(command_file_name()).exists());
    assert!(!run.join("checker/cmd").join(command_file_name()).exists());
    assert_eq!(record["play_checks"], 1);
    assert_eq!(record["replay_sessions"], 9);
    // One ROLE line for each of the two roles, then the builder's lines in their order.
    let roles: Vec<&String> = lines.iter().filter(|line| line.starts_with("ROLE ")).collect();
    assert_eq!(roles.len(), 2, "{lines:?}");
    assert!(roles[0].starts_with("ROLE explorer seconds=") && roles[0].ends_with(" sessions=4 end=answer"));
    assert!(roles[1].starts_with("ROLE checker seconds=") && roles[1].ends_with(" sessions=2 end=answer"));
    let stages: Vec<&str> = lines.iter().filter_map(|line| line.strip_prefix("STAGE ")).collect();
    assert_eq!(
        stages,
        [
            "explore choices=2 dropped=0",
            "select ids=3 streams=1",
            "confirm checked=3 kept=0 relabelled=0 split=0",
            "replay replayed=3 failed=0",
        ]
    );
    assert_eq!(record["lines"].as_array().unwrap().len(), 4);
    assert_eq!(record["roles"]["explorer"]["end"], "answer");
    assert_eq!(record["roles"]["checker"]["sessions"], 2);
}

#[test]
fn a_v2_runs_map_names_both_versions() {
    let d = disc_on(runtime_v2("run-v2"), None, None);
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (true, "finish", "done"), "{lines:?}");
    let made = &d.map()["made"];
    assert_eq!((&made["libbluray"], &made["java"]), (&json!("1.5.0"), &json!(JAVA_VERSION)));
}

#[test]
fn a_menu_without_a_role_choice_ends_well_at_select_and_starts_no_checker() {
    let mut d = disc("run-no-role");
    d.explorer = explorer_plan(["Zebra mono", OTHER_LABEL], "a1");
    let (end, _) = d.run();
    assert_eq!(outcome(&end), (true, "select", "no role choice"));
    assert!(!d.run.join("checker").exists());
    let record = d.record();
    assert_eq!((record["status"].as_str(), record["reason"].as_str()), (Some("ok"), Some("no role choice")));
    assert_eq!(record["sessions_removed"].as_bool(), Some(true));
    assert!(d.run.join("sessions/explorer-1/e004/log.txt").is_file());
}

#[test]
fn a_bad_explorer_answer_fails_the_run_and_makes_no_map() {
    let mut d = disc("run-bad-answer");
    d.explorer["answer"] = json!({"form": ANSWER_FORM, "role": "explorer"});
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "explore", "bad answer"));
    assert!(!d.run.join("map").exists());
    let record = d.record();
    assert_eq!((record["status"].as_str(), record["stage"].as_str()), (Some("failed"), Some("explore")));
    assert_eq!(record["roles"]["explorer"]["end"], "bad answer");
    assert!(lines.iter().any(|line| line.ends_with(" end=void")), "{lines:?}");
    assert!(!d.job().exists(), "the clean-up ran after the failure");
}

#[test]
fn a_checker_ended_at_its_time_stop_fails_the_run() {
    let mut d = disc("run-checker-stop");
    d.checker["fault"] = json!("late-answer");
    d.checker["late_seconds"] = json!(30);
    d.limits.checker = Duration::from_secs(2);
    let started = Instant::now();
    let (end, _) = d.run();
    assert_eq!(outcome(&end), (false, "check", "ended at the time stop"));
    assert!(started.elapsed() < Duration::from_secs(25), "{:?}", started.elapsed());
    assert_eq!(d.record()["roles"]["checker"]["stopped"], "time");
    assert!(!d.job().exists());
}

#[test]
fn a_disputed_id_starts_the_reader_with_its_pictures() {
    let mut d = disc("run-disputed");
    d.checker = checker_plan(ODD_READING);
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (true, "finish", "done"), "{lines:?}");
    assert!(d.run.join("reader/work/shots/c001.png").is_file());
    assert!(d.run.join("reader/work/shots/c001_half.png").is_file());
    assert!(d.run.join("reader/answer.json").is_file());
    assert!(lines.iter().any(|line| line.starts_with("ROLE reader ") && line.ends_with(" end=answer")), "{lines:?}");
    assert_eq!(level(&d.map(), "c001"), "replayed");
}

#[test]
fn no_dispute_starts_no_reader() {
    let d = disc("run-no-dispute");
    let (end, _) = d.run();
    assert!(end.ok, "{end:?}");
    assert!(!d.run.join("reader").exists());
    assert!(d.record()["roles"].get("reader").is_none());
}

#[test]
fn a_missing_worker_fails_the_run_at_guard() {
    let mut d = disc("run-no-worker");
    d.worker = d.m.scratch.0.join("no-such-worker");
    let (end, _) = d.run();
    assert_eq!(outcome(&end), (false, "guard", "text recognition failed"));
    assert_eq!(d.record()["sessions_removed"].as_bool(), Some(true));
}

#[test]
fn the_discs_time_stop_in_the_replays_fails_the_run_and_applies_no_replay() {
    let d = disc("run-disc-stop");
    let replays = d.job().join("replay-1");
    let started = Instant::now();
    // The disc's time is over as soon as the first replay session's folder is there.
    let clock = || if replays.exists() { Duration::from_secs(1_000_000) } else { started.elapsed() };
    let (end, _) = d.run_with(&d.commands(), CancelToken::default(), Some(&clock));
    assert_eq!(outcome(&end), (false, "replay", "the disc's time stop"));
    let map = d.map();
    assert_eq!([level(&map, "play"), level(&map, "c001")], ["checked", "checked"]);
    let record = d.record();
    assert!(record["replay_sessions"].as_u64().unwrap() >= 1);
    assert_eq!(record["sessions_removed"].as_bool(), Some(true));
}

#[test]
fn a_cancel_during_a_role_fails_the_run_after_the_wait_and_the_clean_up() {
    let mut d = disc("run-cancel");
    // The explorer plays one session, then waits in a program it started until the cancel ends it.
    let agent = d.agent.to_str().unwrap().to_string();
    let wait = [agent.as_str(), "--sleeper", "late.txt", "30"];
    d.explorer["commands"] = json!([["lazymkv-menu", "play", "scripts/s01.txt"], wait]);
    let cancel = CancelToken::default();
    let output = d.run.join("explorer/output.txt");
    let raise = cancel.clone();
    let watcher = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(60);
        while Instant::now() < until {
            if fs::read_to_string(&output).is_ok_and(|text| text.contains("CMD 1 exit=")) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        raise.cancel();
    });
    let started = Instant::now();
    let (end, lines) = d.run_with(&d.commands(), cancel, None);
    watcher.join().unwrap();
    // The watcher cancels after the first command whatever came of it, and a session that did not start leaves no log.
    let output = fs::read_to_string(d.run.join("explorer/output.txt")).unwrap_or_default();
    assert!(output.contains("CMD 1 exit=0\n"), "the first session did not run: {lines:?}\n{output}");
    assert_eq!(outcome(&end), (false, "explore", "cancelled"), "{lines:?}");
    assert!(started.elapsed() < Duration::from_secs(25), "{:?}", started.elapsed());
    let record = d.record();
    assert_eq!(record["roles"]["explorer"]["stopped"], "cancel");
    assert_eq!((record["status"].as_str(), record["reason"].as_str()), (Some("failed"), Some("cancelled")));
    assert_eq!(record["sessions_removed"].as_bool(), Some(true));
    assert!(d.run.join("sessions/explorer-1/e001/log.txt").is_file(), "{output}");
    assert!(!d.job().exists());
    assert!(!d.run.join("explorer/cmd").join(command_file_name()).exists());
}

#[test]
fn keep_sessions_leaves_the_session_folders_and_still_copies_the_logs() {
    let mut d = disc("run-keep");
    d.keep_sessions = true;
    let (end, _) = d.run();
    assert!(end.ok, "{end:?}");
    assert!(d.job().join("explorer-1/e001/log.txt").is_file());
    assert!(d.run.join("sessions/explorer-1/e001/log.txt").is_file());
    assert_eq!(
        fs::read(d.job().join("play/v-play-1/log.txt")).unwrap(),
        fs::read(d.run.join("sessions/play/v-play-1/log.txt")).unwrap()
    );
    let record = d.record();
    assert_eq!((record["logs_kept"].as_bool(), record["sessions_removed"].as_bool()), (Some(true), Some(false)));
}

#[test]
fn a_log_that_cannot_be_copied_leaves_the_session_folders() {
    if !cfg!(unix) {
        println!("skipped: no link can be made here");
        return;
    }
    let d = disc_with("run-log-link", Some("log-link"));
    let (end, _) = d.run();
    assert!(!end.ok, "{end:?}");
    assert!(fs::symlink_metadata(d.job().join("explorer-1/e001/log.txt")).unwrap().file_type().is_symlink());
    let record = d.record();
    assert_eq!((record["logs_kept"].as_bool(), record["sessions_removed"].as_bool()), (Some(false), Some(false)));
    assert!(d.job().join("explorer-1/e001/script.txt").is_file());
}

#[test]
fn an_existing_run_folder_or_job_folder_is_refused_before_anything_is_made() {
    let d = disc("run-exists");
    fs::create_dir(&d.run).unwrap();
    fs::write(d.run.join("keep.txt"), "kept").unwrap();
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "prepare", "the run folder exists"));
    assert_eq!(fs::read_dir(&d.run).unwrap().count(), 1);
    assert!(lines.is_empty());
    assert!(!d.job().exists());

    let d = disc("run-job-exists");
    fs::create_dir_all(d.job()).unwrap();
    let (end, _) = d.run();
    assert_eq!(outcome(&end), (false, "prepare", "the job has sessions already"));
    assert!(!d.run.exists());
    assert_eq!(fs::read_dir(d.job()).unwrap().count(), 0);
}

#[test]
fn the_binds_use_the_briefs_numbers() {
    let mut d = disc("run-numbers");
    d.limits.explorer_sessions = 7;
    let (end, _) = d.run();
    assert!(end.ok, "{end:?}");
    let explorer = state(&d.run, "explorer");
    assert_eq!((explorer["cap"].as_u64(), explorer["maxsec"].as_u64()), (Some(7), Some(300)));
    let checker = state(&d.run, "checker");
    assert_eq!((checker["cap"].as_u64(), checker["maxsec"].as_u64()), (Some(2), Some(300)));
    assert_eq!(checker["profile"], profile().to_value());
}

#[test]
fn the_checkers_bind_carries_the_explorers_label_shot() {
    let mut d = disc("run-label-shot");
    d.explorer = explorer_plan([LABEL, OTHER_LABEL], "b2");
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (true, "finish", "done"), "{lines:?}");
    let checker = state(&d.run, "checker");
    assert_eq!(checker["entries"]["c001"]["label_shot"], "b2");
    assert_eq!(checker["entries"]["c002"]["label_shot"], "b2");
}

#[test]
fn the_record_and_the_printed_lines_hold_no_label_and_no_reading() {
    let mut d = disc("run-words");
    d.checker = checker_plan(ODD_READING);
    let (end, lines) = d.run();
    assert!(end.ok, "{end:?}");
    assert!(d.run.join("reader").exists(), "the reading was disputed");
    let record = fs::read_to_string(d.run.join("run.json")).unwrap().to_lowercase();
    let printed = lines.join("\n").to_lowercase();
    for word in ["zebra", "quagga", "commentary", "stereo"] {
        assert!(!record.contains(word), "{word} in run.json");
        assert!(!printed.contains(word), "{word} in the lines");
        assert!(!end.reason.to_lowercase().contains(word));
    }
}

#[test]
fn a_run_whose_first_stage_refuses_makes_nothing() {
    let d = disc("run-no-brief");
    let commands = AgentCommands { explorer: vec![d.agent.to_str().unwrap().to_string()], checker: None, reader: None };
    let (end, lines) = d.run_with(&commands, CancelToken::default(), None);
    assert_eq!(outcome(&end), (false, "prepare", "the agent command never names {brief}"));
    assert!(!d.run.exists() && !d.job().exists());
    assert!(lines.is_empty());
}

#[test]
fn a_relative_run_folder_is_refused() {
    let mut d = disc("run-relative");
    d.run = PathBuf::from("a-relative-run-folder");
    let (end, _) = d.run();
    assert_eq!(outcome(&end), (false, "prepare", "the run folder is not a full path"));
    assert!(!d.run.exists());
}

/// The agent file the verb reads: the three roles' commands of `d`, as the JSON object `from_json` takes.
fn agent_file(d: &Disc) -> PathBuf {
    let commands = d.commands();
    let object = json!({"explorer": commands.explorer, "checker": commands.checker, "reader": commands.reader});
    let file = d.m.scratch.0.join("agent.json");
    fs::write(&file, object.to_string()).unwrap();
    file
}

/// Runs `lazymkv-dev menu run RUN ...` for `d` with the agent file `agent` and `more` flags.
fn verb(d: &Disc, agent: &Path, more: &[&str]) -> (i32, String, String) {
    let text = |path: &Path| path.to_str().unwrap().to_string();
    let mut argv: Vec<String> = ["menu", "run"].map(String::from).to_vec();
    argv.push(text(&d.run));
    argv.extend(["--runtime".to_string(), text(&d.m.runtime_file), "--agent".to_string(), text(agent)]);
    argv.extend(["--disc", "d01", "--job", "job1", "--slug", "made-up-1"].map(String::from));
    argv.extend(["--program".to_string(), env!("CARGO_BIN_EXE_fake-menu-command").to_string()]);
    argv.extend(["--worker".to_string(), text(&d.worker)]);
    argv.extend(more.iter().map(|word| word.to_string()));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&Ctx::for_test(&d.m.scratch.0), &argv, &mut out, &mut err);
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

#[test]
fn the_verb_runs_a_made_up_disc_and_prints_its_last_line() {
    let d = disc("verb-whole");
    let (code, out, err) = verb(&d, &agent_file(&d), &[]);
    assert_eq!((code, err.as_str()), (0, ""), "{out}");
    assert!(out.ends_with("RUN ok stage=finish reason=done\n"), "{out}");
    assert!(out.contains("ROLE explorer ") && out.contains("STAGE explore choices="), "{out}");
    assert_eq!(run_json(&d.run)["status"], "ok");
    assert!(!d.job().exists(), "the sessions were removed");

    let d = disc("verb-keep");
    let (code, out, _) = verb(&d, &agent_file(&d), &["--keep-sessions"]);
    assert_eq!(code, 0, "{out}");
    assert!(d.job().join("explorer-1/e001/log.txt").is_file());
}

#[test]
fn a_failed_run_prints_its_stage_and_reason_and_exits_1() {
    let mut d = disc("verb-failed");
    d.explorer["answer"] = json!({"form": ANSWER_FORM, "role": "explorer"});
    let (code, out, err) = verb(&d, &agent_file(&d), &[]);
    assert_eq!((code, err.as_str()), (1, ""), "{out}");
    assert!(out.ends_with("RUN failed stage=explore reason=bad-answer\n"), "{out}");
}

#[test]
fn an_agent_file_that_is_not_of_its_form_is_refused_before_anything_is_made() {
    let d = disc("verb-bad-agent");
    let bad = d.m.scratch.0.join("bad.json");
    fs::write(&bad, r#"{"explorer": 5}"#).unwrap();
    let (code, out, err) = verb(&d, &bad, &[]);
    assert_eq!((code, err.as_str()), (1, ""), "{out}");
    assert_eq!(out, "RUN failed stage=prepare reason=the-agent-command-is-not-of-its-form\n");
    assert!(!d.run.exists() && !d.job().exists());

    let (code, out, _) = verb(&d, &d.m.scratch.0.join("missing.json"), &[]);
    assert_eq!(code, 1);
    assert_eq!(out, "RUN failed stage=prepare reason=the-agent-file-cannot-be-read\n");

    let big = d.m.scratch.0.join("big.json");
    fs::write(&big, vec![b' '; 64 * 1024 + 1]).unwrap();
    let (code, out, _) = verb(&d, &big, &[]);
    assert_eq!(code, 1);
    assert_eq!(out, "RUN failed stage=prepare reason=the-agent-file-cannot-be-read\n");
    assert!(!d.run.exists() && !d.job().exists());
}

/// The names of the folders directly in `dir`.
fn folders(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_replay_session_that_leaves_a_process_keeps_the_session_folders() {
    let d = disc_faulted("run-left-replay", Some("left"), Some("replay-1"));
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "replay", "a session left a process running"), "{lines:?}");
    let record = d.record();
    assert_eq!(record["process_left"].as_bool(), Some(true));
    assert_eq!((record["logs_kept"].as_bool(), record["sessions_removed"].as_bool()), (Some(true), Some(false)));
    assert_eq!(folders(&d.job()), ["checker-1", "explorer-1", "play", "replay-1"]);
    let replays = folders(&d.job().join("replay-1"));
    assert_eq!(replays.len(), 1, "the replay ended at its first session: {replays:?}");
    // The logs are in the run folder too.
    let copied = d.run.join("sessions/replay-1").join(&replays[0]).join("log.txt");
    let own = d.job().join("replay-1").join(&replays[0]).join("log.txt");
    assert_eq!(fs::read(&copied).unwrap(), fs::read(own).unwrap());
    assert!(d.run.join("sessions/explorer-1/e001/log.txt").is_file());
}

#[test]
fn a_play_check_that_leaves_a_process_keeps_the_session_folders() {
    let d = disc_faulted("run-left-play", Some("left"), Some("v-play-"));
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "check", "a session left a process running"), "{lines:?}");
    let record = d.record();
    assert_eq!(record["process_left"].as_bool(), Some(true));
    assert_eq!(record["sessions_removed"].as_bool(), Some(false));
    assert!(d.job().join("play/v-play-1/log.txt").is_file());
    assert!(d.run.join("sessions/play/v-play-1/log.txt").is_file());
}

#[test]
fn a_play_check_that_leaves_a_process_as_the_discs_time_ends_keeps_the_session_folders() {
    let d = disc_faulted("run-left-play-time", Some("left"), Some("v-play-"));
    let play = d.job().join("play/v-play-1");
    let lock = d.m.root().join("run/session.lock");
    let started = Instant::now();
    // The disc's time is over once Play's first check has its folder and the session lock is free again: the launch
    // has ended, after the launcher's last line, and the check has not looked at the time since. Over as soon as the
    // folder exists, the time could end the launcher before its last line, and then no process is counted as left.
    let launch_ended = || {
        play.exists() && fs::File::open(&lock).is_ok_and(|file| file.try_lock().is_ok() && file.unlock().is_ok())
    };
    let clock = || if launch_ended() { Duration::from_secs(1_000_000) } else { started.elapsed() };
    let (end, lines) = d.run_with(&d.commands(), CancelToken::default(), Some(&clock));
    assert!(lock.is_file(), "the session lock is where the clock looks for it");
    assert_eq!(outcome(&end), (false, "check", "the disc's time stop"), "{lines:?}");
    let record = d.record();
    assert_eq!(record["process_left"].as_bool(), Some(true));
    assert_eq!(record["sessions_removed"].as_bool(), Some(false));
    assert!(play.join("log.txt").is_file());
}

#[test]
fn a_role_void_because_a_session_left_a_process_keeps_the_session_folders() {
    let d = disc_faulted("run-left-role", Some("left"), Some("explorer-1"));
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "explore", "a session left a process running"), "{lines:?}");
    let record = d.record();
    assert_eq!(record["roles"]["explorer"]["end"], "a session left a process running");
    assert_eq!(record["process_left"].as_bool(), Some(true));
    assert_eq!(record["sessions_removed"].as_bool(), Some(false));
    assert!(d.job().join("explorer-1/e001/log.txt").is_file());
}

#[test]
fn a_run_that_ends_well_records_that_no_process_was_left() {
    let d = disc("run-left-none");
    let (end, _) = d.run();
    assert!(end.ok, "{end:?}");
    assert_eq!(d.record()["process_left"].as_bool(), Some(false));
}

#[test]
fn a_second_run_of_the_same_job_is_refused_while_the_first_runs() {
    let mut d = disc("run-same-job");
    // The explorer waits until the cancel ends it, having played no session.
    d.explorer = json!({"fault": "hang"});
    let commands = d.commands();
    let cancel = CancelToken::default();
    let output = d.run.join("explorer/output.txt");
    let second = d.m.scratch.0.join("a second run folder");
    let raise = cancel.clone();
    let (end, (second_end, job_seen)) = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| {
            let until = Instant::now() + Duration::from_secs(60);
            while Instant::now() < until && !fs::read_to_string(&output).is_ok_and(|text| text.contains("agent cwd=")) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let job_seen = d.job().is_dir() && fs::read_dir(d.job()).unwrap().count() == 0;
            let (second_end, _) = d.run_at(&second, &commands, CancelToken::default(), None);
            raise.cancel();
            (second_end, job_seen)
        });
        let (end, _) = d.run_with(&commands, cancel.clone(), None);
        (end, watcher.join().unwrap())
    });
    assert!(job_seen, "the first run claimed its job folder before the agent started");
    assert_eq!(outcome(&second_end), (false, "prepare", "the job has sessions already"));
    assert!(!second.exists(), "the second run made nothing");
    assert_eq!(outcome(&end), (false, "explore", "cancelled"));
    assert_eq!(d.record()["sessions_removed"].as_bool(), Some(true), "the first run's own finish");
}

#[test]
fn links_planted_in_the_run_folder_are_not_written_or_removed_through() {
    if !cfg!(unix) {
        println!("skipped: no link can be made here");
        return;
    }
    let mut d = disc("run-planted-links");
    // The explorer plays its sessions, then puts a link at RUN/sessions and moves its command folder away, leaving a
    // link in its place.
    let outside = d.m.scratch.0.join("outside");
    fs::create_dir_all(outside.join("sessions")).unwrap();
    let text = |path: &Path| path.to_str().unwrap().to_string();
    let mut commands = d.explorer["commands"].as_array().unwrap().clone();
    commands.push(json!(["/bin/ln", "-s", text(&outside.join("sessions")), text(&d.run.join("sessions"))]));
    commands.push(json!(["/bin/mv", text(&d.run.join("explorer/cmd")), text(&outside.join("cmd"))]));
    commands.push(json!(["/bin/ln", "-s", text(&outside.join("cmd")), text(&d.run.join("explorer/cmd"))]));
    d.explorer["commands"] = json!(commands);
    let (end, lines) = d.run();
    assert!(fs::symlink_metadata(d.run.join("sessions")).unwrap().file_type().is_symlink(), "{lines:?}");
    assert!(fs::symlink_metadata(d.run.join("explorer/cmd")).unwrap().file_type().is_symlink());
    assert!(!end.ok, "{end:?}");
    assert_eq!(fs::read_dir(outside.join("sessions")).unwrap().count(), 0, "nothing was written through the link");
    assert!(outside.join("cmd").join(command_file_name()).is_file(), "nothing was removed through the link");
    let record = d.record();
    assert_eq!((record["logs_kept"].as_bool(), record["sessions_removed"].as_bool()), (Some(false), Some(false)));
    assert!(d.job().join("explorer-1/e001/log.txt").is_file());
    // The checker's own copy, in real folders, is still removed.
    assert!(!d.run.join("checker/cmd").join(command_file_name()).exists());
}

#[test]
fn an_id_that_is_a_word_reaches_neither_the_record_nor_the_lines() {
    let mut d = disc("run-word-id");
    d.checker["answer"]["checks"][0]["id"] = json!("Zebra");
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "check", "bad answer"), "{lines:?}");
    let mut d2 = disc("run-word-id-reader");
    d2.checker = checker_plan(ODD_READING);
    d2.reader["answer"]["readings"][0]["id"] = json!("Zebra");
    let (end2, lines2) = d2.run();
    assert_eq!(outcome(&end2), (false, "third-reading", "bad answer"), "{lines2:?}");
    for (d, lines, end) in [(&d, &lines, &end), (&d2, &lines2, &end2)] {
        let record = fs::read_to_string(d.run.join("run.json")).unwrap().to_lowercase();
        let printed = lines.join("\n").to_lowercase();
        let reason = end.reason.to_lowercase();
        assert!(!record.contains("zebra") && !printed.contains("zebra") && !reason.contains("zebra"));
    }
}

#[test]
fn a_role_cut_by_the_discs_remaining_time_fails_the_run_with_the_discs_time_stop() {
    let mut d = disc("run-disc-cap");
    d.explorer = json!({"fault": "hang"});
    d.limits.disc = Duration::from_secs(2);
    let started = Instant::now();
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "explore", "the disc's time stop"), "{lines:?}");
    assert!(started.elapsed() < Duration::from_secs(25), "{:?}", started.elapsed());
    let record = d.record();
    assert_eq!(record["roles"]["explorer"]["stopped"], "time");
    assert_eq!((record["status"].as_str(), record["reason"].as_str()), (Some("failed"), Some("the disc's time stop")));
    // A role cut by its own, smaller, time stop keeps the role's own sentence (a_checker_ended_at_its_time_stop...).
}

#[test]
fn a_role_that_cannot_be_run_after_its_agent_ran_is_still_recorded() {
    let mut d = disc("run-role-err");
    // The agent writes the accepted copy's name in its role folder itself, so the copy cannot be made new.
    d.explorer["files"]["../answer.json"] = json!("made up");
    let (end, lines) = d.run();
    assert_eq!(outcome(&end), (false, "explore", "the role cannot be run"), "{lines:?}");
    let record = d.record();
    assert_eq!(record["roles"]["explorer"]["end"], "the role cannot be run");
    let roles: Vec<&String> = lines.iter().filter(|line| line.starts_with("ROLE ")).collect();
    assert_eq!(roles, ["ROLE explorer seconds=0 sessions=0 end=void"], "{lines:?}");
}

#[test]
fn the_verb_run_hands_its_places_to_the_run() {
    let m = runtime_v2("run-verb-places");
    // A job that is taken in the menu work folder ends the run there, after the runtime was read with its places and
    // the disc was found in that folder.
    fs::create_dir_all(m.session_dir("job")).unwrap();
    let agent = m.scratch.0.join("agent.json");
    fs::write(&agent, r#"["made-up-agent", "{brief}"]"#).unwrap();
    let places = m.places().unwrap();
    let run = m.scratch.0.join("run-folder");
    let mut argv = vec!["menu", "run", run.to_str().unwrap(), "--disc", "d01", "--job", "job"];
    argv.extend(["--runtime", m.runtime_file.to_str().unwrap(), "--agent", agent.to_str().unwrap()]);
    argv.extend(["--launcher", places.launcher.to_str().unwrap(), "--menu-work", places.work.to_str().unwrap()]);
    argv.extend(["--java-home", places.java_home.to_str().unwrap()]);
    let argv: Vec<String> = argv.into_iter().map(String::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&Ctx::for_test(&m.scratch.0), &argv, &mut out, &mut err);
    let (out, err) = (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
    let taken = "RUN failed stage=prepare reason=the-job-has-sessions-already\n";
    assert_eq!((code, out.as_str(), err.as_str()), (1, taken, ""));
    assert!(!run.exists());
}
