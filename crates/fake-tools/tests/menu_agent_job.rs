//! The runner (the engine step, Task 6): `run_job` on a made-up job folder whose kept files hold the made-up menu of
//! the stand-in runtime, with the stand-in agent `fake-agent` playing a made-up plan for each role, `fake-menu-command`
//! bound as `lazymkv-menu` and the stand-in tool `fake-tool` as the text recognition worker; `prune` on made-up
//! folders; the program `fake-menu-run` (the runner's `run_program`, told that the process is not raised) ended by its
//! stop file. Every plan, script, label, name and reading here is made up.

mod common;

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use common::menu::{profile, runtime, runtime_v2, MenuRoot};
use lazymkv_core::ipc::OutputStream;
use lazymkv_core::menu::answer::ANSWER_FORM;
use lazymkv_core::settings::Settings;
use lazymkv_engine::testkit::ci_factor;
use lazymkv_platform::fakes::FakeHost;
use lazymkv_platform::{native_guard, GuardedChild, KillHandle, ProcessGuard, Spawn, StdProcessGuard};
use lazymkv_tools::menu_agent::command::AgentCommands;
use lazymkv_tools::menu_agent::job::{
    job_home, named_env, prune, run_folder, run_job, JobEnd, JobPlan, END_FILE, JOB_FORM, MARK_FILE, MARK_FORM,
    PLAN_FILE, STOP_FILE,
};
use lazymkv_tools::menu_run::setup::{ask_setup, SetupEnd};
use lazymkv_tools::menu_run::tree::listing_sig;
use lazymkv_tools::menu_run::BUSY_TRIES;
use lazymkv_tools::{CancelToken, Limits, ToolCtx};
use serde_json::{json, Value};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
const NOW: u64 = 1_790_000_000;
const DAY: u64 = 86_400;
/// The made-up job's ID.
const JOB: &str = "made-up-1";
/// A made-up disc ID hash.
const DISC_ID: &str = "0123456789abcdef0123456789abcdef01234567";

/// The role choice's made-up label and the other choice's.
const LABEL: &str = "Zebra commentary";
const OTHER_LABEL: &str = "Zebra stereo";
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
/// wrong in every session.
fn menu(fault: Option<&str>) -> String {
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
    })
    .to_string()
}

fn claim(label: &str, session: &str) -> Value {
    json!({"section": SECTION, "label": label, "kind": "audio", "surface": "main", "applies": "at-play",
           "session": session, "label_shot": "a1"})
}

/// The explorer's plan: the start, Play and the two choices, each its own session, then the answer.
fn explorer_plan() -> Value {
    json!({
        "files": {
            "scripts/s01.txt": "state\n",
            "scripts/s02.txt": script(&["ENTER"], "a1"),
            "scripts/s03.txt": script(&["DOWN", "ENTER"], "a1"),
            "scripts/s04.txt": script(&["DOWN", "DOWN", "ENTER"], "a1"),
        },
        "commands": [
            ["lazymkv-menu", "play", "scripts/s01.txt"], ["lazymkv-menu", "play", "scripts/s02.txt"],
            ["lazymkv-menu", "play", "scripts/s03.txt"], ["lazymkv-menu", "play", "scripts/s04.txt"],
        ],
        "answer": {
            "form": ANSWER_FORM, "role": "explorer",
            "start": {"session": "e001", "passed": [], "seconds_to_menu": null},
            "play": {"label": "PLAY", "session": "e002"},
            "choices": [claim(LABEL, "e003"), claim(OTHER_LABEL, "e004")],
            "not_mapped": [], "quirks": [], "blocker": ""
        },
    })
}

fn check_row(id: &str, reading: &str) -> Value {
    json!({"id": id, "highlights": "one", "printed": "text", "heading": SECTION, "reading": reading})
}

/// The checker's plan: one check of each choice, then the answer.
fn checker_plan() -> Value {
    json!({
        "commands": [["lazymkv-menu", "check", "c001"], ["lazymkv-menu", "check", "c002"]],
        "answer": {"form": ANSWER_FORM, "role": "checker",
                   "checks": [check_row("c001", LABEL), check_row("c002", OTHER_LABEL)]},
    })
}

/// A made-up job: the runtime (its root's `disc` folder holds only the runtime's own `d01`), a job folder whose kept
/// files hold the made-up menu and whose listing names two clips, a copy of `fake-agent`, the worker in its own folder,
/// HOME (not made) and the plans of the roles.
struct Job {
    m: MenuRoot,
    job_dir: PathBuf,
    home: PathBuf,
    agent: PathBuf,
    worker: PathBuf,
    explorer: Value,
    checker: Value,
}

fn job(tag: &str) -> Job {
    job_with(tag, None)
}

fn job_with(tag: &str, fault: Option<&str>) -> Job {
    job_on(runtime(tag, "last-line"), fault)
}

/// A job on a runtime of the second form, whose work folder is not there yet: the runner makes it.
fn job_v2(tag: &str, fault: Option<&str>) -> Job {
    let m = runtime_v2(tag);
    fs::remove_dir_all(m.root()).unwrap();
    job_on(m, fault)
}

fn job_on(m: MenuRoot, fault: Option<&str>) -> Job {
    let job_dir = m.scratch.0.join("a job folder");
    fs::create_dir_all(job_dir.join("nav/BDMV")).unwrap();
    fs::create_dir_all(job_dir.join("menu-files/BDMV/JAR")).unwrap();
    fs::write(job_dir.join("nav/fake-menu.json"), menu(fault)).unwrap();
    fs::write(job_dir.join("nav/BDMV/index.bdmv"), "i").unwrap();
    fs::write(job_dir.join("menu-files/BDMV/JAR/00000.jar"), "j").unwrap();
    let listing = json!([
        {"path": "BDMV/index.bdmv", "size": 1},
        {"path": "BDMV/JAR/00000.jar", "size": 1},
        {"path": "BDMV/STREAM/00001.m2ts", "size": 3_000_000},
        {"path": "BDMV/STREAM/00002.m2ts", "size": 0},
    ]);
    fs::write(job_dir.join("files.json"), listing.to_string()).unwrap();
    let agent = m.scratch.0.join(format!("fake-agent{EXE}"));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-agent"), &agent);
    let tools = m.scratch.0.join("worker");
    fs::create_dir_all(&tools).unwrap();
    let worker = tools.join(format!("lazymkv-ocr{EXE}"));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-tool"), &worker);
    fs::write(tools.join("lazymkv-ocr.json"), WRITES_CANNED).unwrap();
    let canned = json!({"file": "x", "luma": [LABEL], "inverted": []});
    fs::write(tools.join("canned.txt"), format!("{canned}\n")).unwrap();
    let home = m.scratch.0.join("a home");
    Job { m, job_dir, home, agent, worker, explorer: explorer_plan(), checker: checker_plan() }
}

impl Job {
    /// The command `fake-agent PLAN {brief} {work}` of each role, its plan written beside the agent.
    fn commands(&self) -> AgentCommands {
        let command = |name: &str, plan: &Value| {
            let file = self.m.scratch.0.join(format!("plan-{name}.json"));
            fs::write(&file, plan.to_string()).unwrap();
            let path = |path: &Path| path.to_str().unwrap().to_string();
            vec![path(&self.agent), path(&file), "{brief}".to_string(), "{work}".to_string()]
        };
        let checker = Some(command("checker", &self.checker));
        AgentCommands { explorer: command("explorer", &self.explorer), checker, reader: None }
    }

    fn plan(&self) -> JobPlan {
        let text = |path: &Path| path.to_str().unwrap().to_string();
        let places = self.m.places();
        JobPlan {
            job: JOB.to_string(),
            job_dir: self.job_dir.clone(),
            home: self.home.clone(),
            runtime: self.m.runtime_file.clone(),
            disc_id_sha1: DISC_ID.to_string(),
            date: "2026-12-16".to_string(),
            commands: self.commands(),
            env: Vec::new(),
            menu: PathBuf::from(env!("CARGO_BIN_EXE_fake-menu-command")),
            worker: self.worker.clone(),
            keep_days: 7,
            profile: profile(),
            launcher: places.as_ref().map(|places| text(&places.launcher)),
            java_home: places.as_ref().map(|places| text(&places.java_home)),
            java_version: places.as_ref().map(|_| "1.8.0_471".to_string()),
            menu_work: places.as_ref().map(|places| text(&places.work)),
        }
    }

    /// Runs the job with `raised` and the cancel `cancel`.
    fn run_as(&self, raised: bool, cancel: CancelToken) -> (JobEnd, Vec<String>) {
        self.run_plan(&self.plan(), raised, cancel, &|_: &str| None)
    }

    /// Runs `plan` with `raised`, the cancel `cancel` and the variables `get_env`.
    fn run_plan(
        &self,
        plan: &JobPlan,
        raised: bool,
        cancel: CancelToken,
        get_env: &dyn Fn(&str) -> Option<String>,
    ) -> (JobEnd, Vec<String>) {
        let host = FakeHost::new("2026-12-16", NOW);
        let limits = Limits::from_settings(&Settings::default());
        let ctx = ToolCtx {
            guard: &StdProcessGuard,
            host: &host,
            limits: &limits,
            cancel,
            on_output: &|_: OutputStream, _: &str| {},
            on_progress: &|_: f64| {},
        };
        let mut lines = Vec::new();
        let end = run_job(&ctx, plan, raised, get_env, NOW, &mut |line| lines.push(line.to_string()));
        (end, lines)
    }

    fn run(&self) -> (JobEnd, Vec<String>) {
        self.run_as(false, CancelToken::default())
    }

    fn root(&self) -> &Path {
        self.m.root()
    }

    /// The disc tree of the job under the runtime's root.
    fn tree(&self) -> PathBuf {
        self.root().join("disc").join(JOB)
    }

    /// How many roles' agents started: each started agent writes `agent cwd=` first in its role's output.
    fn agent_starts(&self) -> usize {
        let run = run_folder(&self.home, JOB);
        ["explorer", "checker", "reader"]
            .iter()
            .filter(|role| {
                fs::read_to_string(run.join(role).join("output.txt")).is_ok_and(|text| text.contains("agent cwd="))
            })
            .count()
    }

    fn end_record(&self) -> JobEnd {
        JobEnd::from_json(&fs::read(job_home(&self.home, JOB).join(END_FILE)).unwrap()).unwrap()
    }
}

fn outcome(end: &JobEnd) -> (bool, &str, &str) {
    (end.ok, end.stage.as_str(), end.reason.as_str())
}

/// Makes the folder `HOME/name` with the runner's mark naming `job`.
fn marked_folder(home: &Path, name: &str, job: &str) -> PathBuf {
    let folder = home.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(MARK_FILE), json!({"form": MARK_FORM, "job": job}).to_string()).unwrap();
    folder
}

/// True while a process started from the program file `program` runs: on Windows a running program's file cannot be
/// removed (the copy is removed when none runs), elsewhere the system's process list names it.
fn program_runs(program: &Path) -> bool {
    if cfg!(windows) {
        return program.exists() && fs::remove_file(program).is_err();
    }
    let out = Command::new("ps").args(["-A", "-o", "command="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().any(|line| line.contains(program.to_str().unwrap()))
}

/// The newest modification time of the file `path`, in seconds since 1970.
fn modified(path: &Path) -> u64 {
    fs::metadata(path).unwrap().modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn a_job_makes_its_map_and_removes_its_tree() {
    let j = job("job-whole");
    let (end, lines) = j.run();
    assert!(end.ok, "{end:?} {lines:?}");
    assert_eq!((end.stage.as_str(), end.reason.as_str()), ("finish", "done"));
    let map_file = run_folder(&j.home, JOB).join("map/menu-map.json");
    let map = lazymkv_core::menu::read(&fs::read_to_string(map_file).unwrap()).unwrap();
    assert_eq!(map.disc.slug, JOB);
    assert_eq!(map.disc.disc_id_sha1.as_deref(), Some(DISC_ID));
    assert_eq!(map.disc.listing_sig, Some(listing_sig(&j.job_dir).unwrap()));
    assert!(!j.tree().exists(), "the tree was removed");
    assert!(!j.root().join("run").join(format!("{JOB}.first")).exists(), "the first session was removed");
    assert!(!j.root().join("run").join(JOB).exists(), "the run's sessions were removed");
    assert_eq!(j.end_record(), end);
    assert_eq!(j.agent_starts(), 2);
    // Nothing was written into the job folder.
    let mut names: Vec<String> =
        fs::read_dir(&j.job_dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["files.json", "menu-files", "nav"]);
}

#[test]
fn a_raised_runner_does_nothing() {
    let j = job("job-raised");
    let (end, _) = j.run_as(true, CancelToken::default());
    assert_eq!(outcome(&end), (false, "rights", "the runner has raised rights"));
    assert!(!j.home.exists());
    assert!(!j.tree().exists());
}

#[test]
fn a_missing_runtime_file_starts_no_agent() {
    let j = job("job-no-runtime");
    fs::remove_file(&j.m.runtime_file).unwrap();
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the runtime file cannot be read"));
    assert_eq!(j.agent_starts(), 0);
    assert!(!j.tree().exists());
    assert_eq!(j.end_record(), end);
}

#[test]
fn a_changed_runtime_file_starts_no_agent() {
    let j = job("job-changed-runtime");
    let driver = j.root().join(common::menu::DRIVER_NAME);
    fs::write(&driver, b"x").unwrap();
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the runtime's files changed"));
    assert_eq!(j.agent_starts(), 0);
    assert!(!j.tree().exists());
}

#[test]
fn a_runtime_that_does_not_play_starts_no_agent() {
    let j = job_with("job-no-java", Some("jvm"));
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "first-session", "the menu runtime did not play a first session"));
    assert_eq!(j.agent_starts(), 0);
    assert!(!j.tree().exists(), "the tree was removed");
    assert!(!j.root().join("run").join(format!("{JOB}.first")).exists());
    assert!(!run_folder(&j.home, JOB).exists());
}

#[test]
fn a_failed_run_hands_over_no_ok() {
    let mut j = job("job-failed");
    j.explorer["fault"] = json!("no-answer");
    let (end, lines) = j.run();
    assert!(!end.ok, "{end:?}");
    assert_eq!(end.stage, "explore", "{lines:?}");
    assert_eq!(j.agent_starts(), 1);
    assert!(!j.tree().exists(), "the tree was removed");
    assert_eq!(j.end_record(), end);
}

#[test]
fn the_stop_file_ends_a_run() {
    let mut j = job("job-stop");
    j.explorer = json!({"fault": "hang"});
    let plan_file = j.job_dir.join(PLAN_FILE);
    fs::write(&plan_file, j.plan().to_json()).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_fake-menu-run"))
        .arg("job")
        .arg(&plan_file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // The stop file is written once the agent runs, so that the run ends in its own stage.
    let until = Instant::now() + Duration::from_secs(60);
    while j.agent_starts() == 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    let started = Instant::now();
    fs::write(j.job_dir.join(STOP_FILE), "").unwrap();
    // A shared CI runner ends processes slowly at times, so both waits stretch there as the engine's tests' do.
    let limit = Duration::from_secs(15) * ci_factor();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the runner did not end within {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(status.code(), Some(0));
    let end = j.end_record();
    assert_eq!(outcome(&end), (false, "explore", "cancelled"));
    assert!(!j.tree().exists(), "the tree was removed");
    let until = Instant::now() + Duration::from_secs(10) * ci_factor();
    while program_runs(&j.agent) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(!program_runs(&j.agent), "the hanging agent was ended");
}

#[test]
fn a_job_cancelled_before_it_starts_starts_no_agent() {
    let j = job("job-cancelled");
    let cancel = CancelToken::default();
    cancel.cancel();
    let (end, lines) = j.run_as(false, cancel);
    assert!(!end.ok, "{end:?} {lines:?}");
    assert_eq!(j.agent_starts(), 0);
    assert!(!j.tree().exists());
}

#[test]
fn a_named_variables_value_is_in_no_line_and_not_in_the_end_record() {
    const VALUE: &str = "made-up-value-of-a-key-7";
    let mut j = job("job-env-value");
    j.explorer["fault"] = json!("env");
    let mut plan = j.plan();
    plan.env = vec!["AGENT_MADE_UP_KEY".to_string()];
    let get = |name: &str| (name == "AGENT_MADE_UP_KEY").then(|| VALUE.to_string());
    let (end, lines) = j.run_plan(&plan, false, CancelToken::default(), &get);
    assert!(end.ok, "{end:?} {lines:?}");
    let output = fs::read_to_string(run_folder(&j.home, JOB).join("explorer/output.txt")).unwrap();
    assert!(output.contains(&format!("AGENT_MADE_UP_KEY={VALUE}")), "the agent got the variable");
    assert!(lines.iter().all(|line| !line.contains(VALUE)), "{lines:?}");
    let record = fs::read_to_string(job_home(&j.home, JOB).join(END_FILE)).unwrap();
    assert!(!record.contains(VALUE), "{record}");
}

#[test]
fn a_plan_that_is_refused_whole_makes_nothing() {
    let j = job("job-plan-refused");
    let mut bad_command = j.plan();
    bad_command.commands.explorer = vec!["relative-agent".to_string(), "{brief}".to_string()];
    let cases: [(&str, JobPlan); 4] = [
        ("home", JobPlan { home: PathBuf::from("a relative home"), ..j.plan() }),
        ("worker", JobPlan { worker: j.m.scratch.0.join("no such worker"), ..j.plan() }),
        ("command", bad_command),
        ("date", JobPlan { date: "16 December".to_string(), ..j.plan() }),
    ];
    for (case, plan) in cases {
        let (end, lines) = j.run_plan(&plan, false, CancelToken::default(), &|_: &str| None);
        assert_eq!(outcome(&end), (false, "plan", "the job plan is refused"), "{case}");
        assert_eq!(lines.len(), 1, "{case}: {lines:?}");
        assert!(lines[0].starts_with("JOB plan refused: "), "{case}: {lines:?}");
        assert!(!j.home.exists() && !Path::new("a relative home").exists(), "{case}: HOME was made");
        assert_eq!(j.agent_starts(), 0, "{case}");
        assert!(!j.tree().exists(), "{case}");
    }
}

#[test]
fn a_second_job_cleans_up_after_a_cut_short_one() {
    let mut j = job("job-cut-short");
    j.explorer["fault"] = json!("no-answer");
    marked_folder(&j.home, "old", "old");
    fs::write(j.home.join("old/note.txt"), "x").unwrap();
    fs::create_dir_all(j.root().join("disc/old/BDMV")).unwrap();
    fs::create_dir_all(j.root().join("run/old/explorer-1")).unwrap();
    fs::create_dir_all(j.root().join("run/old.first/s1")).unwrap();
    fs::create_dir_all(j.root().join("disc/old.lazymkv-new/BDMV")).unwrap();
    let (end, _) = j.run();
    assert_eq!(end.stage, "explore", "{end:?}");
    assert!(!j.root().join("disc/old").exists());
    assert!(!j.root().join("run/old").exists());
    assert!(!j.root().join("run/old.first").exists(), "the first session's folder was removed");
    assert!(!j.root().join("disc/old.lazymkv-new").exists(), "the part folder was removed");
    assert!(j.home.join("old").is_dir(), "a young folder stays");
    let old = JobEnd::from_json(&fs::read(j.home.join("old").join(END_FILE)).unwrap()).unwrap();
    assert_eq!(outcome(&old), (false, "clean-up", "the run was cut short"));
    assert!(j.root().join("disc/d01").is_dir(), "the runtime's own disc stays");
}

#[test]
fn an_old_run_folder_is_removed_and_a_young_one_kept() {
    let j = job("job-age");
    let ended = JobEnd { ok: true, stage: "finish".to_string(), reason: "done".to_string(), seconds: 1 };
    marked_folder(&j.home, "aged", "aged");
    fs::create_dir_all(j.home.join("aged/run")).unwrap();
    fs::write(j.home.join("aged/run/run.json"), "{}").unwrap();
    fs::write(j.home.join("aged").join(END_FILE), ended.to_json()).unwrap();
    let files = [END_FILE, "run/run.json", MARK_FILE];
    let newest = files.iter().map(|name| modified(&j.home.join("aged").join(name))).max().unwrap();
    prune(&j.home, j.root(), 7, newest + 6 * DAY, &mut |_| {});
    assert!(j.home.join("aged/run/run.json").is_file(), "six days old is kept");
    prune(&j.home, j.root(), 7, newest + 8 * DAY, &mut |_| {});
    assert!(!j.home.join("aged").exists(), "eight days old is removed");
}

#[test]
fn prune_leaves_what_it_did_not_make() {
    let j = job("job-prune-other");
    fs::create_dir_all(&j.home).unwrap();
    fs::create_dir_all(j.root().join("disc/other/BDMV")).unwrap();
    prune(&j.home, j.root(), 7, NOW, &mut |_| {});
    assert!(j.root().join("disc/other/BDMV").is_dir(), "a tree with no folder in HOME stays");
    if !cfg!(unix) {
        println!("skipped: no link can be made here");
        return;
    }
    #[cfg(unix)]
    {
        let elsewhere = j.m.scratch.0.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("keep.txt"), "kept").unwrap();
        std::os::unix::fs::symlink(&elsewhere, j.home.join("linked")).unwrap();
        fs::create_dir_all(j.root().join("disc/linked")).unwrap();
        prune(&j.home, j.root(), 7, modified(&elsewhere.join("keep.txt")) + 100 * DAY, &mut |_| {});
        assert!(fs::symlink_metadata(j.home.join("linked")).unwrap().file_type().is_symlink());
        assert!(elsewhere.join("keep.txt").is_file(), "nothing old was removed through the link");
        assert!(!elsewhere.join(END_FILE).exists(), "nothing was written through the link");
        assert!(j.root().join("disc/linked").is_dir(), "a link in HOME names no job");
    }
}

#[test]
fn the_plan_file_round_trips() {
    let j = job("job-plan-file");
    let mut plan = j.plan();
    plan.commands = AgentCommands {
        explorer: ["C:\\Program Files\\agent\\agent.exe", "--say", "a \"b\"", "{brief}"].map(String::from).to_vec(),
        checker: None,
        reader: None,
    };
    plan.env = vec!["AGENT_KEY".to_string()];
    assert_eq!(JobPlan::from_json(&plan.to_json()), Ok(plan.clone()));
    let mut value: Value = serde_json::from_slice(&plan.to_json()).unwrap();
    assert_eq!(value["form"], JOB_FORM);
    value["form"] = json!("lazymkv menu agent job v0");
    assert!(JobPlan::from_json(value.to_string().as_bytes()).is_err());
    let mut extra: Value = serde_json::from_slice(&plan.to_json()).unwrap();
    extra["more"] = json!(1);
    assert!(JobPlan::from_json(extra.to_string().as_bytes()).is_err());
    let reason = "the listing names no clip".to_string();
    let end = JobEnd { ok: false, stage: "tree".to_string(), reason, seconds: 3 };
    assert_eq!(JobEnd::from_json(&end.to_json()), Ok(end));
    assert!(JobEnd::from_json(&plan.to_json()).is_err());
}

#[test]
fn named_env_leaves_out_what_is_reserved() {
    let names = ["AGENT_KEY", "", "A=B", "LAZYMKV_X", "path", "UNSET"].map(String::from);
    let get = |name: &str| match name {
        "AGENT_KEY" => Some("made-up value".to_string()),
        "path" => Some("/made/up".to_string()),
        _ => None,
    };
    let (pairs, left) = named_env(&names, &get);
    assert_eq!(pairs, [("AGENT_KEY".to_string(), "made-up value".to_string())]);
    assert_eq!(left, ["", "A=B", "LAZYMKV_X", "path", "UNSET"]);
    let many: Vec<String> = (0..40).map(|at| format!("AGENT_{at}")).collect();
    let all = |_: &str| Some("x".to_string());
    let (pairs, left) = named_env(&many, &all);
    assert_eq!((pairs.len(), left.len()), (32, 8));
    let twice = ["AGENT_KEY", "agent_key"].map(String::from);
    let (pairs, left) = named_env(&twice, &all);
    assert_eq!((pairs.len(), left), (1, vec!["agent_key".to_string()]));
}

#[test]
fn a_second_runner_or_a_job_run_before_is_refused_and_writes_nothing() {
    let j = job("job-locked");
    fs::create_dir_all(&j.home).unwrap();
    let held = fs::OpenOptions::new().write(true).create(true).truncate(false).open(j.home.join("run.lock")).unwrap();
    held.lock().unwrap();
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "plan", "another agent run is going"));
    assert!(!job_home(&j.home, JOB).exists());
    // Closing the file is not enough: a program that another test starts at this moment has a copy of it for an
    // instant, and the lock lives as long as the last copy.
    held.unlock().unwrap();
    drop(held);
    fs::create_dir_all(job_home(&j.home, JOB)).unwrap();
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "plan", "a folder of this job exists already"));
    assert!(!job_home(&j.home, JOB).join(END_FILE).exists());
    assert!(!j.tree().exists());
}

#[test]
fn a_runtime_root_inside_the_work_folder_starts_no_agent() {
    let mut j = job("job-root-in-home");
    // HOME is the scratch folder, which holds the runtime's root.
    j.home = j.m.scratch.0.clone();
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the runtime's root lies inside the work folder"));
    assert_eq!(j.agent_starts(), 0);
    assert!(!j.root().join(END_FILE).exists() && !j.root().join(MARK_FILE).exists(), "the root is untouched");
    assert!(j.root().join("disc/d01").is_dir() && !j.tree().exists());
}

#[test]
fn a_job_folder_inside_the_work_folder_starts_no_agent() {
    let mut j = job("job-folder-in-home");
    fs::create_dir_all(&j.home).unwrap();
    let moved = j.home.join("a job folder");
    fs::rename(&j.job_dir, &moved).unwrap();
    j.job_dir = moved;
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the job folder lies inside the work folder"));
    assert_eq!(j.agent_starts(), 0);
    let mut names: Vec<String> =
        fs::read_dir(&j.job_dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["files.json", "menu-files", "nav"], "the job folder is untouched");
    assert!(!j.tree().exists());
}

#[test]
fn prune_leaves_a_folder_without_the_runners_mark() {
    let j = job("job-prune-unmarked");
    fs::create_dir_all(j.home.join("plain")).unwrap();
    fs::write(j.home.join("plain/old.txt"), "x").unwrap();
    marked_folder(&j.home, "borrowed", "another");
    fs::write(j.home.join("borrowed/old.txt"), "x").unwrap();
    fs::create_dir_all(j.root().join("disc/plain/BDMV")).unwrap();
    fs::create_dir_all(j.root().join("disc/borrowed/BDMV")).unwrap();
    let mut lines = Vec::new();
    prune(&j.home, j.root(), 7, modified(&j.home.join("plain/old.txt")) + 100 * DAY, &mut |line| {
        lines.push(line.to_string())
    });
    for name in ["plain", "borrowed"] {
        assert!(j.home.join(name).join("old.txt").is_file(), "{name} was removed");
        assert!(!j.home.join(name).join(END_FILE).exists(), "{name} got an end record");
        assert!(j.root().join("disc").join(name).join("BDMV").is_dir(), "{name}'s tree was removed");
    }
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn a_job_marks_its_own_folder() {
    let mut j = job("job-mark");
    j.explorer["fault"] = json!("no-answer");
    let (end, _) = j.run();
    assert!(!end.ok);
    let mark: Value = serde_json::from_slice(&fs::read(job_home(&j.home, JOB).join(MARK_FILE)).unwrap()).unwrap();
    assert_eq!(mark, json!({"form": MARK_FORM, "job": JOB}));
}

/// The words the stand-in launcher wrote down, one a call.
fn calls(j: &Job) -> Vec<String> {
    let text = fs::read_to_string(j.root().join("fake-launch-calls.txt")).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

/// Makes the work folder of a v2 job and says how the stand-in launcher answers.
fn launcher_orders(j: &Job, orders: Value) {
    fs::create_dir_all(j.root()).unwrap();
    fs::write(j.root().join("fake-launch.json"), orders.to_string()).unwrap();
}

#[test]
fn a_v2_job_sets_up_once_and_plays_through_the_launcher() {
    let j = job_v2("job-v2", None);
    assert!(!j.root().exists());
    let (end, lines) = j.run();
    assert!(j.root().is_dir(), "the runner made the work folder");
    let calls = calls(&j);
    assert_eq!(calls.get(..2), Some(&["setup".to_string(), "launch".to_string()][..]), "{calls:?} {end:?} {lines:?}");
    assert_eq!(calls.iter().filter(|word| *word == "setup").count(), 1);
    assert_eq!(outcome(&end), (true, "finish", "done"), "{lines:?}");
    assert_eq!(j.end_record(), end);
    assert!(!j.root().join("uncleaned.txt").exists() && !j.root().join("kept").exists());
    assert!(!j.tree().exists(), "the tree was removed");
}

#[test]
fn a_refused_profile_ends_the_job_at_set_up() {
    let j = job_v2("job-v2-refused", None);
    launcher_orders(&j, json!({"setup": "fail"}));
    let (end, _) = j.run();
    let reason = "the container profile could not be made (call=CreateAppContainerProfile error=5)";
    assert_eq!(outcome(&end), (false, "set-up", reason));
    assert_eq!(j.end_record(), end);
    assert_eq!(calls(&j), ["setup"]);
    assert_eq!(j.agent_starts(), 0);
    assert!(!j.tree().exists());
}

#[test]
fn every_other_answer_of_the_set_up_ends_the_job_there() {
    for (order, reason) in [
        ("garbage", "the launcher gave no answer"),
        ("silent", "the launcher gave no answer"),
        ("test-build", "the container profile could not be made (call=test_build error=0)"),
    ] {
        let j = job_v2(&format!("job-v2-{order}"), None);
        launcher_orders(&j, json!({"setup": order}));
        let (end, _) = j.run();
        assert_eq!(outcome(&end), (false, "set-up", reason), "{order}");
        assert_eq!(calls(&j), ["setup"], "{order}");
    }
}

#[test]
fn a_failed_first_session_names_the_launchers_cause() {
    let j = job_v2("job-v2-late-setup", Some("late-setup"));
    let (end, _) = j.run();
    let reason = "the menu runtime did not play a first session \
                  (cause=setup rc=70 call=CreateProcessAsUserW error=267)";
    assert_eq!(outcome(&end), (false, "first-session", reason));
    assert_eq!(j.agent_starts(), 0);
}

#[test]
fn a_first_session_without_a_line_says_so() {
    let j = job_v2("job-v2-no-line", Some("no-line"));
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "first-session", "the menu runtime did not play a first session (no line)"));
}

#[test]
fn a_busy_set_up_is_tried_again() {
    let j = job_v2("job-v2-busy", None);
    launcher_orders(&j, json!({"busy_first": 1}));
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (true, "finish", "done"));
    assert_eq!(calls(&j).get(..3).map(|words| words.join(" ")), Some("setup setup launch".to_string()));
}

/// How many times the stand-in launcher was asked for a set-up.
fn set_ups(j: &Job) -> u32 {
    calls(j).iter().filter(|word| *word == "setup").count() as u32
}

/// A guard that counts, for each process it starts, its end and the dropping of each of its two output streams.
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
fn a_launcher_that_stays_busy_is_given_up_after_its_tries() {
    let j = job_v2("job-v2-always-busy", None);
    launcher_orders(&j, json!({"busy_first": 1000}));
    // A new program's first start can be slow, so it is made before the tries are timed.
    let warm = Command::new(j.m.launcher()).arg("--teardown").arg("--work").arg(j.root()).output().unwrap();
    assert!(!warm.stdout.is_empty());
    // The tries end at their count or once that many pauses have passed, whichever comes first. Each try takes its own
    // time besides the pause, so here the time ends them, after about 0.9 s, short of the count. How few tries that
    // leaves depends on how long a launch takes, down to one when the first is slow.
    let never = || false;
    let pause = Duration::from_millis(30);
    assert_eq!(ask_setup(j.m.launcher(), j.root(), &StdProcessGuard, &never, pause), SetupEnd::Busy);
    assert!((1..BUSY_TRIES).contains(&set_ups(&j)), "{:?}", calls(&j));

    // The cancel comes only once the first launcher has ended by itself and its whole answer was read, so it cannot end
    // that launcher; without it the pause would be a minute.
    let before = set_ups(&j);
    let ended = Arc::new(AtomicUsize::new(0));
    let guard = Counting(native_guard(), Arc::clone(&ended));
    let cancel = || ended.load(Ordering::SeqCst) >= 3;
    let started = Instant::now();
    let end = ask_setup(j.m.launcher(), j.root(), &guard, &cancel, Duration::from_secs(60));
    assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
    assert_eq!(end, SetupEnd::Busy);
    assert_eq!(set_ups(&j), before + 1, "no second try");
}

#[test]
fn a_v2_runtime_needs_a_plan_with_places_and_a_work_folder_it_can_make() {
    let j = job_v2("job-v2-places", None);
    let none = JobPlan { launcher: None, java_home: None, java_version: None, menu_work: None, ..j.plan() };
    let (end, _) = j.run_plan(&none, false, CancelToken::default(), &|_: &str| None);
    assert_eq!(outcome(&end), (false, "runtime", "the job plan does not fit the runtime file"));
    fs::remove_dir_all(job_home(&j.home, JOB)).unwrap();
    fs::write(j.root(), "a file").unwrap();
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the menu work folder cannot be made"));
    assert_eq!(j.end_record(), end);
    assert!(calls(&j).is_empty());
}

#[test]
fn a_v2_work_folder_may_not_hold_home_nor_home_the_programs() {
    let mut j = job_v2("job-v2-inside", None);
    let scratch = j.m.scratch.0.clone();
    // HOME is the release's folder, which holds the programs' folder.
    j.home = scratch.join("rel");
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the runtime's root lies inside the work folder"));
    // HOME lies inside the programs' folder.
    j.home = scratch.join("rel/menu-runtime/home");
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the work folder lies inside the runtime's root"));
    // HOME lies inside the menu work folder.
    j.home = j.root().join("home");
    let (end, _) = j.run();
    assert_eq!(outcome(&end), (false, "runtime", "the work folder lies inside the runtime's root"));
    // The menu work folder, which the runner makes, lies inside HOME.
    j.home = scratch.join("a home");
    let work = j.home.join("menu work").to_str().unwrap().to_string();
    let plan = JobPlan { menu_work: Some(work), ..j.plan() };
    let (end, _) = j.run_plan(&plan, false, CancelToken::default(), &|_: &str| None);
    assert_eq!(outcome(&end), (false, "runtime", "the runtime's root lies inside the work folder"));
    assert!(calls(&j).is_empty());
}

#[test]
fn a_refused_first_session_names_the_refusal() {
    let j = job_v2("job-v2-unclean", None);
    // A session is noted whose folder cannot be deleted: a file stands where its job's folder would be.
    fs::create_dir_all(j.root().join("run")).unwrap();
    fs::write(j.root().join("run/old"), "a file").unwrap();
    fs::write(j.root().join("uncleaned.txt"), "old/a/e001\n").unwrap();
    let (end, _) = j.run();
    let reason = "the menu runtime did not play a first session (a session's folder could not be removed)";
    assert_eq!(outcome(&end), (false, "first-session", reason));
    assert_eq!(j.end_record(), end);
    assert_eq!(calls(&j), ["setup"], "no session was launched");
    assert_eq!(j.agent_starts(), 0);
}
