//! The engine's Decide over a job's own menu map (plan: agent mode step 5, Task 5): `<job folder>/menu-map.json` is
//! read, when it is there, through the reader `lazymkv-dev decide --menu` uses; and the whole job with agent mode on
//! the stand-ins (the engine step, Task 9).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::menu::{runtime as menu_runtime, runtime_v2, MenuRoot};
use common::{
    clock_at, hold_without_watchdogs, masked, samples, seen, skip_the_scenarios_film, times, with_speeds,
    without_folder, Client, ProbeHold, FILM, SPEEDS,
};
use lazymkv_clients::{record_url, HttpTransport};
use lazymkv_core::ipc::{Envelope, Reply};
use lazymkv_core::job::Event;
use lazymkv_core::menu::answer::ANSWER_FORM;
use lazymkv_core::menu::{FILE_NAME, FIXTURE};
use lazymkv_core::pace::{PaceKind, Sample};
use lazymkv_core::record::Transition;
use lazymkv_core::review::Note;
use lazymkv_dev::evidence::Ctx;
use lazymkv_engine::testkit::{ci_factor, EntryThere, Harness, NewsSeen};
use lazymkv_engine::{AgentSeam, RuntimeAccess};
use lazymkv_platform::{native_guard, plain_user_starter};
use lazymkv_tools::menu_agent::job::{job_home, run_folder, END_FILE, PLAN_FILE};
use lazymkv_tools::menu_java::{HOME_VALUE, JRE_KEY};
use lazymkv_tools::menu_run::places::real_path;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

fn harness() -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], json!({}))
}

fn job_id(h: &Harness) -> String {
    format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase())
}

/// The made-up map of `lazymkv-core`'s tests with `disc_id` as its disc ID.
fn map_for(disc_id: &str) -> String {
    let mut map: Value = serde_json::from_str(FIXTURE).unwrap();
    map["disc"]["disc_id_sha1"] = json!(disc_id);
    serde_json::to_string_pretty(&map).unwrap()
}

/// The job's meta.json `disc_id`, which the stand-in disc's recording wrote.
fn disc_id_of(dir: &Path) -> String {
    let meta: Value = serde_json::from_slice(&fs::read(dir.join("meta.json")).unwrap()).unwrap();
    meta["disc_id"].as_str().expect("the job's meta.json has a disc_id").to_string()
}

/// Runs the job to Filed and returns its id. With `map` given, `menu-map.json` gets the text `map` makes from the job's
/// own disc ID before the title is ripped, so before Decide.
fn run(h: &Harness, map: Option<Box<dyn Fn(&str) -> String + Send + Sync>>) -> String {
    let id = job_id(h);
    if let Some(map) = map {
        let dir = h.job_dir(&id);
        h.on_spawn(&["mkv", "disc:0", KEY], move || {
            let text = map(&disc_id_of(&dir));
            fs::write(dir.join(FILE_NAME), text).unwrap();
        });
    }
    h.insert("tok0", "movie-direct");
    h.wait("Filed", |h| h.transitions(&id).iter().any(|line| line.new.as_str() == "Filed"));
    id
}

/// decide.json without the harness's own folder.
fn decide_text(h: &Harness, id: &str) -> String {
    masked(h, &fs::read_to_string(h.job_dir(id).join(KEY).join("decide.json")).unwrap())
}

/// decide.json writes a Windows folder with forward slashes in one place and as JSON's doubled backslashes in
/// another, and neither is the form `Path::display` gives.
#[test]
fn a_folder_is_masked_in_each_form_decide_json_writes() {
    let text = r#"{"a": "C:/Users/x/engine-harness-1-2/data", "b": "C:\\Users\\x\\engine-harness-1-2\\data"}"#;
    let root = r"C:\Users\x\engine-harness-1-2";
    assert_eq!(without_folder(text, root), r#"{"a": "<harness>/data", "b": "<harness>\\data"}"#);
    let text = r#"{"a": "/tmp/engine-harness-1-2/data"}"#;
    assert_eq!(without_folder(text, "/tmp/engine-harness-1-2"), r#"{"a": "<harness>/data"}"#);
}

fn decision_of(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap()["decision"].clone()
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

fn has_note(h: &Harness, id: &str) -> bool {
    h.record(id).notes.iter().any(|noted| noted.note == Note::MenuMapNotUsed)
}

#[test]
fn a_job_with_a_map_decides_with_it() {
    let h = harness();
    let id = run(&h, Some(Box::new(map_for)));
    let text = decide_text(&h, &id);
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert!(doc["menu"]["identity"].as_str().unwrap().starts_with("disc_id matches"), "{}", doc["menu"]);
    let at = |word: &str| text.find(word).unwrap_or_else(|| panic!("{word}"));
    assert!(at("\"menu\"") < at("\"audio_rule_version\""));
    assert!(at("\"menu\"") < at("\"lazymkv_version\""));
    assert!(!has_note(&h, &id));
    assert_eq!(step_lines(&h, &id), Vec::<String>::new());
}

#[test]
fn a_map_of_another_disc_is_shown_and_does_not_act() {
    let without = harness();
    let plain = run(&without, None);
    let h = harness();
    let id = run(&h, Some(Box::new(|_| map_for("0123456789ABCDEF0123456789ABCDEF01234567"))));
    let doc: Value = serde_json::from_str(&decide_text(&h, &id)).unwrap();
    let skipped = doc["menu"]["skipped"].as_str().unwrap().to_string();
    assert!(skipped.starts_with("the map is for another disc: disc_id differs"), "{skipped}");
    assert_eq!(doc["decision"], decision_of(&decide_text(&without, &plain)));
    let record = h.record(&id);
    let noted: Vec<_> = record.notes.iter().filter(|noted| noted.note == Note::MenuMapNotUsed).collect();
    assert_eq!(noted.len(), 1, "{:?}", record.notes);
    assert_eq!(noted[0].detail, "the job's menu map is for another disc");
    let log = job_log(&h, &id);
    assert_eq!(log.matches("menu map: not used: the job's menu map is for another disc").count(), 1, "{log}");
}

/// SC-8: a Decide run that uses a map removes a note set before (here by a Decide over a map that did not read).
#[test]
fn a_decide_that_uses_a_map_removes_a_stale_note() {
    let h = harness();
    let id = job_id(&h);
    let dir = h.job_dir(&id);
    h.on_spawn(&["mkv", "disc:0", KEY], move || fs::write(dir.join(FILE_NAME), "{").unwrap());
    h.insert("tok0", "movie-direct");
    h.run_until("Decided");
    assert!(has_note(&h, &id), "{:?}", h.record(&id).notes);
    let dir = h.job_dir(&id);
    fs::write(dir.join(FILE_NAME), map_for(&disc_id_of(&dir))).unwrap();
    h.restart();
    h.wait("Filed", |h| h.transitions(&id).iter().any(|line| line.new.as_str() == "Filed"));
    let doc: Value = serde_json::from_str(&decide_text(&h, &id)).unwrap();
    assert!(doc["menu"]["identity"].as_str().unwrap().starts_with("disc_id matches"), "{}", doc["menu"]);
    assert!(!has_note(&h, &id), "{:?}", h.record(&id).notes);
}

#[test]
fn a_map_that_does_not_read_decides_as_today() {
    let without = harness();
    let plain = run(&without, None);
    let h = harness();
    let id = run(&h, Some(Box::new(|_| "{".to_string())));
    assert_eq!(decide_text(&h, &id), decide_text(&without, &plain));
    let log = job_log(&h, &id);
    assert!(log.lines().any(|line| line.starts_with("menu map: not used: ")), "{log}");
    let record = h.record(&id);
    let noted: Vec<_> = record.notes.iter().filter(|noted| noted.note == Note::MenuMapNotUsed).collect();
    assert_eq!(noted.len(), 1, "{:?}", record.notes);
    assert_eq!(noted[0].detail, "the job's menu map does not read");
    assert_eq!(step_lines(&without, &plain), Vec::<String>::new());
}

// ---- The whole job with agent mode on the stand-ins (the engine step, Task 9) ----
//
// Each job below runs through the real engine with the real step and runner code: the step starts the runner
// `fake-menu-run` with the plain starter, the runner plays the stand-in agent `fake-agent` for each role on the
// stand-in runtime `fake-menu-runtime`, with `fake-menu-command` bound as `lazymkv-menu` and a copy of `fake-tool` as
// the text recognition worker, as `menu_agent_job.rs` sets them up. The disc is movie-direct's with the five files of
// step 3's Java-menu fixture (`engine_menu_files.rs`), so a job with the mode on keeps menu files; they add no clip,
// so the disc's fingerprint and its recorded lookups do not change. Every plan, label and menu here is made up.

/// The five files a Java disc adds, as `engine_menu_files.rs`' `JAVA_FILES`.
const JAVA_FILES: [(&str, &[u8]); 5] = [
    ("BDMV/BDJO/00000.bdjo", b"BDJO0200"),
    ("BDMV/JAR/00000.jar", b"PK\x03\x04jar"),
    ("BDMV/JAR/00000/a.png", b"\x89PNG"),
    ("BDMV/CLIPINF/00001.clpi", b"HDMV0200"),
    ("CERTIFICATE/id.bdmv", b"BDID0200"),
];
/// The disc of these jobs: movie-direct's with a second sound track, so that the menu has a track to name and a map of
/// it can change what is kept.
const DISC: [&str; 2] = ["movie-direct", "movie-direct-two-audio"];
const EXE: &str = std::env::consts::EXE_SUFFIX;
/// The step's mark in the job folder.
const MARK_FILE: &str = "menu-agent.json";
/// The step's line when the runner was started.
const STARTED: &str = "menu map: the agent run started (it can take up to 3 hours)";
/// The start of a line of an end that made no map.
const NOT_MADE: &str = "menu map: not made: ";
/// The step's line when no map is needed.
const NOT_NEEDED: &str = "menu map: not made: nothing in the disc's menu can change what you keep";
/// Decide's line when an answer has changed that.
const NEEDED_LATE: &str =
    "menu map: not made: the disc's menu can now change what you keep, but its map is made only right after the rip";
/// The step's line, after a restart, for a job whose runner was stopped while its explorer ran: the runner's end
/// record, read back once.
const STOPPED_IN_EXPLORE: &str = "menu map: not made: explore: cancelled";
/// The engine's line of a Decide that read its inputs back (design part 5.10).
const READ_BACK: &str = "decide inputs read back from the job folder with lazymkv-dev's readers (design part 5.10)";
/// The role choice's made-up label and the other choice's, and their made-up section.
const LABEL: &str = "Zebra commentary";
const OTHER_LABEL: &str = "Zebra stereo";
const SECTION: &str = "Audio";
/// The canned scenario of the worker: the file after `--out` is a copy of `canned.txt`.
const WRITES_CANNED: &str =
    r#"{"responses":[{"args_contain":["frame"],"creates":[{"arg_after":"--out","copy_from":"canned.txt"}]}]}"#;
/// How long a test waits for a job or a run of the stand-ins: 60 s, times `ci_factor`.
const JOB_WAIT: Duration = Duration::from_secs(60);

/// A script of the made-up menu: the keys, then playlist 800 awaited, the picture `shot` and a state line.
fn script(keys: &[&str], shot: &str) -> String {
    let keys: String = keys.iter().map(|key| format!("key {key}\n")).collect();
    format!("{keys}until PLAYLIST 800 30000\nshot {shot}\nstate\n")
}

/// The made-up menu, as `menu_agent_job.rs`' `menu`: `ENTER` plays with audio 1; `DOWN ENTER` and `DOWN DOWN ENTER`
/// play with audio 2.
fn made_up_menu() -> String {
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
        "fault": null,
    })
    .to_string()
}

fn claim(label: &str, session: &str) -> Value {
    json!({"section": SECTION, "label": label, "kind": "audio", "surface": "main", "applies": "at-play",
           "session": session, "label_shot": "a1"})
}

/// The explorer's plan, as `menu_agent_job.rs`' `explorer_plan`.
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

/// The checker's plan, as `menu_agent_job.rs`' `checker_plan`.
fn checker_plan() -> Value {
    json!({
        "commands": [["lazymkv-menu", "check", "c001"], ["lazymkv-menu", "check", "c002"]],
        "answer": {"form": ANSWER_FORM, "role": "checker",
                   "checks": [check_row("c001", LABEL), check_row("c002", OTHER_LABEL)]},
    })
}

/// What a job with the mode on needs outside the harness: the stand-in runtime (its root and HOME both in its own
/// scratch folder, neither inside the other, and the job folder in the harness's), a copy of `fake-agent`, the role
/// plans beside it, which a test may write again, and the worker in its own folder. With `release`, the runtime is one
/// of the second form that the engine finds by itself.
struct Agent {
    m: MenuRoot,
    home: PathBuf,
    agent: PathBuf,
    worker: PathBuf,
    release: Option<Release>,
}

/// What the engine's seam says of the machine for a runtime in the release's layout.
struct Release {
    /// The home of the one Java that the registry knows; None: it knows nothing.
    java: Option<String>,
    access: Arc<CountedAccess>,
}

/// The access entry of a release's runtime folder, kept in memory: it is there once it was added. It keeps the folder
/// of every look and of every add.
#[derive(Default)]
struct CountedAccess {
    looks: Mutex<Vec<PathBuf>>,
    adds: Mutex<Vec<PathBuf>>,
}

impl RuntimeAccess for CountedAccess {
    fn present(&self, folder: &Path) -> std::io::Result<bool> {
        self.looks.lock().unwrap().push(folder.to_path_buf());
        Ok(self.adds.lock().unwrap().iter().any(|added| added == folder))
    }

    fn add(&self, folder: &Path) -> std::io::Result<()> {
        self.adds.lock().unwrap().push(folder.to_path_buf());
        Ok(())
    }
}

fn agent(tag: &str) -> Agent {
    agent_on(menu_runtime(tag, "last-line"), None)
}

/// `agent` on a runtime of the second form in the release's layout: no setting names it or a Java. The work folder is
/// left for the runner to make.
fn agent_v2(tag: &str) -> Agent {
    let m = runtime_v2(tag);
    fs::remove_dir_all(m.root()).unwrap();
    let java = m.scratch.0.join("java").to_str().unwrap().to_string();
    agent_on(m, Some(Release { java: Some(java), access: Arc::default() }))
}

fn agent_on(m: MenuRoot, release: Option<Release>) -> Agent {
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
    let a = Agent { m, home, agent, worker, release };
    a.plan("explorer", &explorer_plan());
    a.plan("checker", &checker_plan());
    a
}

impl Agent {
    fn plan_file(&self, role: &str) -> PathBuf {
        self.m.scratch.0.join(format!("plan-{role}.json"))
    }

    /// Writes the plan of `role`, which its next start plays.
    fn plan(&self, role: &str, plan: &Value) {
        fs::write(self.plan_file(role), plan.to_string()).unwrap();
    }

    /// The settings of the mode on: `fake-agent PLAN {brief} {work}` for the explorer and the checker, and, but for a
    /// release's, the stand-in runtime.
    fn settings(&self) -> Value {
        let path = |path: &Path| path.to_str().unwrap().to_string();
        let command = |role: &str| json!([path(&self.agent), path(&self.plan_file(role)), "{brief}", "{work}"]);
        let commands = json!({"explorer": command("explorer"), "checker": command("checker")});
        let mut settings = json!({"menu_agent_command": commands});
        if self.release.is_none() {
            settings["tool_paths"] = json!({"menu_runtime": path(&self.m.runtime_file)});
        }
        settings
    }

    /// The step's seam: the plain starter, HOME, the stand-in runner and menu command, the worker, a lock of its own
    /// and no variable; for a release's also the launcher, the runtime file, the work folder, the registry's Java and
    /// the access entry.
    fn seam(&self) -> AgentSeam {
        let seam = AgentSeam {
            starter: plain_user_starter(native_guard()),
            home: Some(self.home.clone()),
            runner: Some(PathBuf::from(env!("CARGO_BIN_EXE_fake-menu-run"))),
            menu: Some(PathBuf::from(env!("CARGO_BIN_EXE_fake-menu-command"))),
            worker: Some(self.worker.clone()),
            launcher: None,
            release_runtime: None,
            menu_work: None,
            path_var: None,
            registry: Arc::new(|_: &str, _: &str| None),
            access: Arc::new(EntryThere),
            lock: Arc::default(),
            env: Arc::new(|_: &str| None),
        };
        let Some(release) = &self.release else { return seam };
        let java = release.java.clone();
        AgentSeam {
            launcher: Some(self.m.launcher().to_path_buf()),
            release_runtime: Some(self.m.runtime_file.clone()),
            menu_work: Some(self.m.root().to_path_buf()),
            registry: Arc::new(move |key: &str, value: &str| {
                java.clone().filter(|_| key == JRE_KEY && value == HOME_VALUE)
            }),
            access: Arc::clone(&release.access) as _,
            ..seam
        }
    }

    /// How many roles' agents started for `job`, as `menu_agent_job.rs` counts them: each started agent writes
    /// `agent cwd=` first in its role's output.
    fn starts(&self, job: &str) -> usize {
        let run = run_folder(&self.home, job);
        ["explorer", "checker", "reader"]
            .iter()
            .filter(|role| {
                fs::read_to_string(run.join(role).join("output.txt")).is_ok_and(|text| text.contains("agent cwd="))
            })
            .count()
    }
}

/// A harness on `scenarios` (movie-direct first) whose engine was restarted with `a`'s seam, with the mode on when
/// `on`, and whose disc holds the Java files. For a release's runtime no setting names a Java, in place of the
/// harness's stand-in, so that the engine looks for one itself.
fn harness_with(a: &Agent, scenarios: &[&str], on: bool) -> Harness {
    harness_keeping(a, scenarios, on, json!({}))
}

/// `harness_with` with these answers in the place of the harness's own.
fn harness_keeping(a: &Agent, scenarios: &[&str], on: bool, keep: Value) -> Harness {
    let mut settings = if on { a.settings() } else { json!({}) };
    if a.release.is_some() {
        settings["tool_paths"]["java"] = Value::Null;
    }
    settings["keep"] = keep;
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings);
    h.set_agent_seam(a.seam());
    h.restart();
    let root = h.volume_root("movie-direct");
    for (path, bytes) in JAVA_FILES {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
    }
    h
}

/// Puts the made-up menu into the job's `nav` folder before the title is ripped, so before the step: the stand-in
/// runtime reads it from the disc tree's top folder, and a recording keeps only a disc's real navigation files there.
fn give_the_made_up_menu(h: &Harness, id: &str) {
    give_menu(h, id, made_up_menu());
}

/// `give_the_made_up_menu` with the menu's text given.
fn give_menu(h: &Harness, id: &str, menu: String) {
    let nav = h.job_dir(id).join("nav");
    h.on_spawn(&["mkv", "disc:0", KEY], move || fs::write(nav.join("fake-menu.json"), &menu).unwrap());
}

/// Inserts the disc and gives the job its made-up menu; returns the job's id.
fn start_job(h: &Harness) -> String {
    let id = job_id(h);
    give_the_made_up_menu(h, &id);
    h.insert("tok0", "movie-direct");
    id
}

/// Waits (`JOB_WAIT`) until `done` holds, polling every 50 ms; panics naming `what`.
fn wait_long(h: &Harness, what: &str, done: impl Fn(&Harness) -> bool) {
    h.deliver();
    let cap = JOB_WAIT * ci_factor();
    let deadline = Instant::now() + cap;
    while !done(h) {
        assert!(Instant::now() < deadline, "waited {cap:?} for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn filed(h: &Harness, id: &str) -> bool {
    h.transitions(id).iter().any(|line| line.new.as_str() == "Filed")
}

/// Waits (`JOB_WAIT`) until the job `id` is Filed; a panic shows every job's transitions and the job's job.log.
fn wait_filed(h: &Harness, id: &str, what: &str) {
    let cap = JOB_WAIT * ci_factor();
    let deadline = Instant::now() + cap;
    h.deliver();
    while !(h.job_ids().iter().any(|known| known == id) && filed(h, id)) {
        if Instant::now() >= deadline {
            let jobs: Vec<String> = h.job_ids().iter().map(|job| format!("{job}: {:?}", h.transitions(job))).collect();
            let log = fs::read_to_string(h.job_dir(id).join("job.log")).unwrap_or_default();
            panic!("waited {cap:?} for {what}; jobs {jobs:?}; job.log:\n{log}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Runs the job to Filed and returns its id.
fn run_to_filed(h: &Harness) -> String {
    let id = start_job(h);
    wait_filed(h, &id, "Filed");
    id
}

/// The job.log lines of the step.
fn step_lines(h: &Harness, id: &str) -> Vec<String> {
    job_log(h, id).lines().filter(|line| line.starts_with("menu map:")).map(str::to_string).collect()
}

fn notes_of(h: &Harness, id: &str) -> Vec<String> {
    details(h, id, Note::MenuMapNotUsed)
}

/// The details of the job's notes of this kind.
fn details(h: &Harness, id: &str, note: Note) -> Vec<String> {
    h.record(id).notes.iter().filter(|noted| noted.note == note).map(|noted| noted.detail.clone()).collect()
}

/// Every kind and every language kept.
fn everything() -> Value {
    json!({
        "sound_languages": "every", "commentaries": "keep", "sound_for_blind": "keep", "music_only": "keep",
        "picture_in_picture": "keep", "simpler_copy": "keep", "same_track_twice": "keep", "subtitle_languages": "every",
        "special_subtitles": "keep", "further_subtitles": "keep",
    })
}

/// The languages of the job plan's profile, for the menu, the sound and the subtitles, once the runner is started.
fn player_languages(h: &Harness, id: &str) -> [String; 3] {
    let plan: Value = serde_json::from_slice(&fs::read(h.job_dir(id).join(PLAN_FILE)).unwrap()).unwrap();
    ["menu_lang", "audio_lang", "pg_lang"].map(|name| plan["profile"][name].as_str().unwrap().to_string())
}

/// Waits until the job `id` is decided, whatever it decides.
fn wait_decided(h: &Harness, id: &str) {
    wait_decisions(h, id, 1);
}

/// The same for the decision with this number.
fn wait_decisions(h: &Harness, id: &str, count: usize) {
    let decided = |h: &Harness| {
        let is_one = |line: &Transition| matches!(line.event, Some(Event::DecisionDone { .. }));
        h.transitions(id).iter().filter(|line| is_one(line)).count()
    };
    wait_long(h, "DecisionDone", |h| h.job_ids().iter().any(|known| known == id) && decided(h) >= count);
}

/// Agent mode costs money each time it starts, so a map that can change nothing is not made (KP4-R9).
#[test]
fn a_map_that_can_change_nothing_starts_no_agent() {
    // Every kind and track kept; then the harness's own answers over a title with one sound track (KP4-R13).
    for (tag, scenarios, keep) in [("none-kept", &DISC[..], everything()), ("none-one", &DISC[..1], json!({}))] {
        let a = agent(tag);
        let h = harness_keeping(&a, scenarios, true, keep);
        let id = run_to_filed(&h);
        assert_eq!(step_lines(&h, &id), [NOT_NEEDED], "{tag}");
        assert_eq!(details(&h, &id, Note::MenuMapNotNeeded), [NOT_NEEDED], "{tag}");
        assert!(notes_of(&h, &id).is_empty(), "{tag}");
        for name in [MARK_FILE, PLAN_FILE, FILE_NAME] {
            assert!(!h.job_dir(&id).join(name).exists(), "{tag}: {name}");
        }
        assert!(!a.home.exists(), "{tag}");
        let job = Client::open(&h).snapshot()["jobs"][0].clone();
        assert_eq!(job["id"], id.as_str());
        let notes = job["notes"].as_array().unwrap().iter();
        let shown: Vec<&Value> = notes.filter(|noted| noted["note"] == "menu_map_not_needed").collect();
        assert_eq!(shown.len(), 1, "{tag}: {job}");
        assert_eq!(shown[0]["detail"], NOT_NEEDED);
    }
}

/// The second title of `one_and_two_tracks`.
const OTHER: &str = "t01-00801";

/// The answers that make title 0 the film, and title 1 this.
fn with_the_other(other: Value) -> Value {
    json!({"titles": [{"title": 0, "role": "feature"}, other]})
}

fn longer_cut() -> Value {
    json!({"title": 1, "role": "cut", "edition": "Longer Cut"})
}

fn not_wanted() -> Value {
    json!({"title": 1, "role": "ignored"})
}

/// A disc with two titles, KEY with one sound track and `OTHER` with two, both ripped, and `overrides` as the job's
/// answers before anything is decided. The job's ID.
fn one_and_two_tracks(a: &Agent, overrides: Value) -> (Harness, String) {
    let h = harness_with(a, &[DISC[0], DISC[1], "movie-direct-rivals"], true);
    let recorded = |scenario: &str, name: &str| {
        let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
        fs::read_to_string(scenarios.join(scenario).join(name)).unwrap()
    };
    let edited = |name: &str, change: &dyn Fn(String) -> String| {
        let path = h.tools().join(name);
        fs::write(&path, change(fs::read_to_string(&path).unwrap())).unwrap();
    };
    let second = recorded(DISC[1], "scan.txt");
    let track: Vec<String> = second
        .lines()
        .filter(|line| line.starts_with("SINFO:0,2,"))
        .map(|line| line.replacen("SINFO:0,", "SINFO:1,", 1))
        .collect();
    edited("scan.txt", &|scan| format!("{}\n{}\n", scan.trim_end(), track.join("\n")));
    for name in ["ident-raw.json", "header-raw.json", "ffprobe-streams.json"] {
        fs::write(h.tools().join(format!("one-{name}")), recorded(DISC[0], name)).unwrap();
    }
    // What is filed is title 0 alone.
    for name in ["partial-ident.json", "header-partial.json"] {
        fs::write(h.tools().join(name), recorded(DISC[0], name)).unwrap();
    }
    let ident = r#"{"args_contain":["-J","title_t00.mkv"],"stdout":""#;
    edited("mkvmerge.json", &|text| text.replacen(&format!("{ident}ident"), &format!("{ident}one-ident"), 1));
    let header = r#"{"args_contain":["stream_disposition","title_t00.mkv"],"stdout":""#;
    let one = |text: String| text.replacen(&format!("{header}header"), &format!("{header}one-header"), 1);
    edited("ffprobe-files.json", &one);
    let probe = r#"{"args_contain":["-show_streams","title_t00.mkv"],"stdout":"one-ffprobe-streams.json"},"#;
    edited("ffprobe.json", &|text| text.replacen(r#"{"responses":["#, &format!(r#"{{"responses":[{probe}"#), 1));

    let id = job_id(&h);
    give_the_made_up_menu(&h, &id);
    h.insert("tok0", "movie-direct");
    h.run_until("Ejected");
    let answers = json!({"format": "lazymkv review v1", "overrides": overrides, "reviews": []});
    fs::write(h.job_dir(&id).join("review.json"), answers.to_string()).unwrap();
    h.restart();
    (h, id)
}

/// Two cuts of the film: the first has one sound track, the second one has two.
#[test]
fn one_title_that_needs_it_is_enough() {
    let a = agent("one-title");
    let (h, id) = one_and_two_tracks(&a, with_the_other(longer_cut()));
    wait_decided(&h, &id);
    let due = [KEY, OTHER].map(|key| {
        let passes = fs::read(h.job_dir(&id).join(key).join("passes.json")).unwrap();
        serde_json::from_slice::<Value>(&passes).unwrap()["menu_map"]["due"].clone()
    });
    assert_eq!(due, [json!(false), json!(true)]);
    assert_eq!(step_lines(&h, &id)[0], STARTED);
    assert_eq!(a.starts(&id), 2);
    assert!(details(&h, &id, Note::MenuMapNotNeeded).is_empty());
}

/// An answer after the first decision runs Decide alone, so no map is made for it, and the job says so in place of what
/// is no longer true. It holds nothing: the titles are asked about for what was not measured.
#[test]
fn an_answer_that_makes_the_map_due_replaces_the_note() {
    let a = agent("late-need");
    let (h, id) = one_and_two_tracks(&a, with_the_other(not_wanted()));
    wait_filed(&h, &id, "Filed");
    let said = |h: &Harness| (details(h, &id, Note::MenuMapNotNeeded), notes_of(h, &id));
    let line = |line: &str| vec![line.to_string()];
    assert_eq!(said(&h), (line(NOT_NEEDED), vec![]));
    let mut c = Client::open(&h);
    c.snapshot();
    let answer = |action: &str, other: Value| {
        json!({"job": id, "action": action, "overrides": with_the_other(other)})
    };
    c.ok("review_action", answer("refinalise", longer_cut()));
    wait_decisions(&h, &id, 2);
    assert_eq!(said(&h), (vec![], line(NEEDED_LATE)));
    assert_eq!(step_lines(&h, &id), [NOT_NEEDED, NEEDED_LATE]);
    // The answer taken back: what the job said first is true again.
    c.ok("review_action", answer("approve", not_wanted()));
    wait_decisions(&h, &id, 3);
    assert_eq!(said(&h), (line(NOT_NEEDED), vec![]));
    assert_eq!(step_lines(&h, &id), [NOT_NEEDED, NEEDED_LATE, NOT_NEEDED]);
    // With a map in the job folder, put there by hand, only that one is spoken of: first one of another disc, then the
    // right one.
    let put = |disc_id: &str| fs::write(h.job_dir(&id).join(FILE_NAME), map_for(disc_id)).unwrap();
    let is_filed = |h: &Harness| h.state_of(&id) == "Filed";
    wait_long(&h, "Filed", is_filed);
    c.ok("review_action", answer("refinalise", longer_cut()));
    wait_decisions(&h, &id, 4);
    assert_eq!(said(&h), (vec![], line(NEEDED_LATE)));
    put("0123456789ABCDEF0123456789ABCDEF01234567");
    c.ok("review_action", answer("approve", not_wanted()));
    wait_decisions(&h, &id, 5);
    assert_eq!(said(&h), (vec![], line("the job's menu map is for another disc")));
    wait_long(&h, "Filed", is_filed);
    put(&disc_id_of(&h.job_dir(&id)));
    c.ok("review_action", answer("refinalise", longer_cut()));
    wait_decisions(&h, &id, 6);
    assert_eq!(said(&h), (vec![], vec![]));
    assert_eq!(a.starts(&id), 0);
    assert!(!h.job_dir(&id).join(MARK_FILE).exists());
}

/// The mark says that a run was started, which has cost its price: what it left is taken, although no map is due.
#[test]
fn a_run_that_was_started_is_still_brought_in() {
    let a = agent("started-before");
    let h = harness_keeping(&a, &DISC, true, everything());
    let id = job_id(&h);
    let dir = h.job_dir(&id);
    h.on_spawn(&["mkv", "disc:0", KEY], move || {
        let mark = json!({"form": "lazymkv menu agent step v1", "state": "started", "outcome": null, "line": STARTED,
                          "started": 1, "ended": null});
        fs::write(dir.join(MARK_FILE), mark.to_string()).unwrap();
        fs::write(dir.join(FILE_NAME), map_for(&disc_id_of(&dir))).unwrap();
    });
    h.insert("tok0", "movie-direct");
    wait_filed(&h, &id, "Filed");
    assert_eq!(step_lines(&h, &id), ["menu map: made (found after the engine stopped)"]);
    let mark: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join(MARK_FILE)).unwrap()).unwrap();
    assert_eq!((&mark["state"], &mark["outcome"]), (&json!("ended"), &json!("map")));
    let doc: Value = serde_json::from_str(&decide_text(&h, &id)).unwrap();
    assert!(doc["menu"].is_object(), "{doc}");
    assert_eq!((a.starts(&id), notes_of(&h, &id).len()), (0, 0));
    assert!(details(&h, &id, Note::MenuMapNotNeeded).is_empty());
}

/// One sound track, so that no map would be due by the answers. A job without them makes it as it did, and its player
/// has three times English for a French film too.
#[test]
fn a_job_from_before_the_update_makes_its_map_as_before() {
    let a = agent("before-the-update");
    let h = harness_with(&a, &DISC[..1], true);
    a_french_film(&h);
    let id = start_job(&h);
    h.run_until("Ejected");
    let path = h.job_dir(&id).join("settings.json");
    let mut own: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(own.as_object_mut().unwrap().remove("keep").is_some());
    fs::write(&path, own.to_string()).unwrap();
    h.restart();
    wait_decided(&h, &id);
    assert_eq!(step_lines(&h, &id)[0], STARTED);
    assert_eq!(player_languages(&h, &id), ["eng"; 3]);
    assert_eq!(a.starts(&id), 2);
    assert!(details(&h, &id, Note::MenuMapNotNeeded).is_empty());
}

/// The what-to-keep design, part 9.2: the menu itself stays an English one, whose labels the rules read.
#[test]
fn the_player_gets_the_first_languages_and_an_english_menu() {
    for (first, expected) in [("none", ["eng", "fra", "eng"]), ("deu", ["eng", "fra", "deu"])] {
        let a = agent(&format!("languages-{first}"));
        let keep = json!({"first_language": "own", "first_subtitles": first, "subtitle_languages": "every"});
        let h = harness_keeping(&a, &DISC, true, keep);
        a_french_film(&h);
        let id = start_job(&h);
        wait_decided(&h, &id);
        assert_eq!(player_languages(&h, &id), expected, "{first}");
    }
}

/// TMDb's record of the film with this original language.
fn film_in(h: &Harness, language: &str) -> Vec<u8> {
    let film = fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap();
    let mut film: Value = serde_json::from_slice(&film).unwrap();
    film["original_language"] = json!(language);
    film.to_string().into_bytes()
}

/// TMDb says from the start that the film is French.
fn a_french_film(h: &Harness) {
    h.http().answer(&record_url(FILM), 200, &film_in(h, "fr"));
    skip_the_scenarios_film(h);
}

/// Makes the job's copy of TMDb's record stale just before its first Probe, so that the film's name is owed from then
/// on until TMDb is asked again.
fn owe_the_name(h: &Harness, id: &str) {
    let path = h.job_dir(id).join("tmdb-record.json");
    h.on_spawn(&["-show_streams"], move || {
        let mut copy: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        copy["fetched_at"] = json!("2026-01-01");
        fs::write(&path, copy.to_string()).unwrap();
    });
}

/// KP4-E24: a run before the name would be in English, and a job has only one. The job waits for the name first, as its
/// Decide would, and the map is made after it.
#[test]
fn no_agent_starts_while_the_name_is_owed() {
    let a = agent("name-owed");
    let own = json!({"sound_languages": ["own"], "first_language": "own"});
    let h = harness_keeping(&a, &[DISC[0], "movie-direct-three-audio"], true, own);
    let id = start_job(&h);
    owe_the_name(&h, &id);
    let is_waiting = |h: &Harness| h.transitions(&id).iter().any(|line| line.new.as_str() == "AwaitingLookup");
    wait_long(&h, "AwaitingLookup", |h| h.job_ids().contains(&id) && is_waiting(h));
    assert_eq!((a.starts(&id), step_lines(&h, &id)), (0, vec![]));
    assert!(!h.job_dir(&id).join(MARK_FILE).exists());
    h.http().answer(&record_url(FILM), 200, &film_in(&h, "fr"));
    h.fire_timers();
    wait_decided(&h, &id);
    assert_eq!(a.starts(&id), 2);
    assert_eq!(player_languages(&h, &id), ["eng", "fra", "eng"]);
    let lines = step_lines(&h, &id);
    assert_eq!((lines.len(), lines[0].as_str()), (2, STARTED), "{lines:?}");
}

/// The same where TMDb answers at once, just before the map: what it says counts, not the tables from before it. The
/// menu can change what is kept only where the movie's own language is left out.
#[test]
fn a_name_that_comes_just_before_the_map_counts() {
    let mut keep = everything();
    keep["sound_languages"] = json!(["eng"]);
    for (before, now, starts) in [("en", "fr", 2), ("fr", "en", 0)] {
        let a = agent(&format!("name-now-{now}"));
        let h = harness_keeping(&a, &[DISC[0], "movie-direct-three-audio"], true, keep.clone());
        for language in [before, now] {
            h.http().answer(&record_url(FILM), 200, &film_in(&h, language));
        }
        // The scenario's own two answers: the film without a language, and a time-out.
        let taken = [(); 2].map(|()| h.http().get(&record_url(FILM), &[]).is_ok());
        assert_eq!(taken, [true, false]);
        let id = start_job(&h);
        owe_the_name(&h, &id);
        wait_decided(&h, &id);
        assert!(job_log(&h, &id).contains("the TMDb copy tmdb-record.json was fetched again"));
        let lines = step_lines(&h, &id);
        let first = if starts > 0 { STARTED } else { NOT_NEEDED };
        assert_eq!((a.starts(&id), lines[0].as_str()), (starts, first), "{now}: {lines:?}");
    }
}

#[test]
fn a_job_with_the_mode_on_files_with_its_map() {
    let a = agent("whole-job-map");
    let h = harness_with(&a, &DISC, true);
    let id = run_to_filed(&h);
    let lines = step_lines(&h, &id);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], STARTED);
    assert!(lines[1].starts_with("menu map: made in "), "{lines:?}");
    let run_map = run_folder(&a.home, &id).join("map").join(FILE_NAME);
    assert_eq!(fs::read(h.job_dir(&id).join(FILE_NAME)).unwrap(), fs::read(run_map).unwrap());
    let doc: Value = serde_json::from_str(&decide_text(&h, &id)).unwrap();
    assert!(doc["menu"]["identity"].as_str().unwrap().starts_with("disc_id matches"), "{}", doc["menu"]);
    assert!(!has_note(&h, &id));
    assert!(!a.m.root().join("disc").join(&id).exists(), "the job's disc tree was removed");
    assert_eq!(a.starts(&id), 2);
    assert_eq!(h.state_of(&id), "Filed");
    // The step says that it begins before it says so in job.log, and it is measured.
    let of_the_map = |news: &NewsSeen| news.work.kind == PaceKind::MenuMap;
    let news: Vec<NewsSeen> = h.news().into_iter().filter(of_the_map).collect();
    let [began, ended] = &news[..] else { panic!("{news:?}") };
    assert_eq!((&began.work.title, began.work.size, began.done), (&None, None, false));
    assert!(ended.done && ended.ms.is_some(), "{ended:?}");
    let at = job_log(&h, &id).lines().position(|line| line == STARTED).unwrap();
    assert!((began.log_lines..ended.log_lines).contains(&at), "{at}: {news:?}");
}

/// The map counts before its turn, after the pass over the two sound tracks. While it is made the clients hear the
/// step's limit and no fraction, and the end stands still as long as the map takes no longer than its middle time.
#[test]
fn the_menu_step_says_its_limit_and_counts_down() {
    let a = agent("whole-job-times");
    a.plan("explorer", &json!({"fault": "hang"}));
    let h = harness_with(&a, &DISC, true);
    hold_without_watchdogs(&h);
    with_speeds(&h, &[&SPEEDS[..], &[(PaceKind::MenuMap, 840)]].concat());
    let mut c = Client::open(&h);
    let probe = ProbeHold::new(&h);
    let id = start_job(&h);
    h.deliver();
    assert!(probe.wait_reached(), "the film was never probed");
    let words = "In the library at about 01:05, if nothing has to be asked.";
    assert_eq!(times(&seen(&h, &id)), (None, Some(1200 + 840 + 1800), words));
    probe.release();
    wait_long(&h, "the agent's start", |_| a.starts(&id) == 1);
    let is_it = |push: &Envelope| push.kind == "progress" && push.payload["step"] == "MakeMenuMap";
    let said = c.until("the menu step's progress", is_it).pop().unwrap().payload;
    assert_eq!((&said["job"], &said["title"], &said["fraction"]), (&json!(id), &Value::Null, &json!(0.0)));
    assert_eq!(said["limit_s"], json!(14_400));
    let words = "In the library at about 00:45, if nothing has to be asked.";
    let end = (None, Some(840 + 1800), words);
    assert_eq!(times(&seen(&h, &id)), end);
    clock_at(&h, 300);
    assert_eq!(times(&seen(&h, &id)), end);
}

#[test]
fn a_map_that_was_made_leaves_a_sample() {
    let a = agent("whole-job-sample");
    let h = harness_with(&a, &DISC, true);
    let id = run_to_filed(&h);
    assert!(h.job_dir(&id).join(FILE_NAME).is_file());
    let maps: Vec<Sample> = samples(&h).into_iter().filter(|sample| sample.kind == PaceKind::MenuMap).collect();
    let [map] = &maps[..] else { panic!("{maps:?}") };
    assert_eq!((&map.size, &map.drive, &map.disc), (&None, &None, &None));
}

/// The same job with the mode off. The Java-menu fixture's own tests stop at Fingerprinted and compare with no stored
/// decide.json, so this one asserts the document has no `menu` key; the next test compares its document with this one.
#[test]
fn the_mode_off_is_todays_job() {
    let a = agent("whole-job-off");
    let h = harness_with(&a, &DISC, false);
    let id = job_id(&h);
    h.insert("tok0", "movie-direct");
    wait_filed(&h, &id, "Filed");
    assert_eq!(step_lines(&h, &id), Vec::<String>::new());
    let dir = h.job_dir(&id);
    for name in [MARK_FILE, FILE_NAME, "menu-files", PLAN_FILE] {
        assert!(!dir.join(name).exists(), "{name}");
    }
    let doc: Value = serde_json::from_str(&decide_text(&h, &id)).unwrap();
    assert!(doc.get("menu").is_none(), "{doc}");
    assert!(!a.home.exists());
    assert_eq!(h.state_of(&id), "Filed");
}

/// decide.json as JSON with the two settings of the mode, which the document shows among the job's settings, as they
/// are with the mode off: `menu_agent_command` `[]` and `tool_paths.menu_runtime` null.
fn with_mode_settings_off(text: &str) -> Value {
    let mut doc: Value = serde_json::from_str(text).unwrap();
    let settings = &mut doc["plan"]["settings"];
    assert!(settings["menu_agent_command"]["explorer"].is_array(), "{settings}");
    settings["menu_agent_command"] = json!([]);
    settings["tool_paths"]["menu_runtime"] = Value::Null;
    doc
}

/// A job whose agent leaves no answer decides as the job with the mode off, with one line and the note. The documents
/// are compared as JSON with the two settings of the mode set as they are off, since decide.json shows the job's
/// settings; nothing else differs.
#[test]
fn a_failed_agent_changes_nothing_but_the_line_and_the_note() {
    let off = agent("whole-job-failed-off");
    let without = harness_with(&off, &DISC, false);
    let plain = job_id(&without);
    without.insert("tok0", "movie-direct");
    wait_filed(&without, &plain, "Filed with the mode off");
    let a = agent("whole-job-failed");
    let mut explorer = explorer_plan();
    explorer["fault"] = json!("no-answer");
    a.plan("explorer", &explorer);
    let h = harness_with(&a, &DISC, true);
    let id = run_to_filed(&h);
    let plain_doc: Value = serde_json::from_str(&decide_text(&without, &plain)).unwrap();
    assert_eq!(with_mode_settings_off(&decide_text(&h, &id)), plain_doc);
    let lines = step_lines(&h, &id);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], STARTED);
    assert!(lines[1].starts_with(NOT_MADE), "{lines:?}");
    assert_eq!(notes_of(&h, &id), [lines[1].clone()]);
    assert!(!h.job_dir(&id).join(FILE_NAME).exists());
    assert_eq!(a.starts(&id), 1);
}

/// The engine is stopped while the stand-in agent waits, as a restart stops it (`Harness::restart`: the running steps
/// are cancelled and their results dropped, so the job stays in Inspecting; a forced `shutdown` request would fail it
/// as a cancel does, design part 3.8). The stop returns only once the step's wait for the runner has ended. The sign
/// that no runner is left is the runner's own: its end record is there when the stop returns and the run's lock file,
/// which it holds while it runs, can be taken. It does not prove that the agent process itself is gone, only that the
/// runner stopped waiting for it and ended its job. After the restart the step starts nothing and reads that end
/// record back once, so its line gives the runner's stage and reason.
#[test]
fn an_engine_stopped_in_a_run_goes_on_without_a_second_start() {
    let a = agent("whole-job-stopped");
    a.plan("explorer", &json!({"fault": "hang"}));
    let h = harness_with(&a, &DISC, true);
    let id = start_job(&h);
    wait_long(&h, "the agent's start", |_| a.starts(&id) == 1);
    let asked = Instant::now();
    h.restart();
    let cap = Duration::from_secs(30) * ci_factor();
    assert!(asked.elapsed() < cap, "the stop and start took {:?}", asked.elapsed());
    assert!(job_home(&a.home, &id).join(END_FILE).is_file(), "the runner wrote its end record");
    let lock = fs::OpenOptions::new().write(true).open(a.home.join("run.lock")).unwrap();
    assert!(lock.try_lock().is_ok(), "the runner still holds its lock");
    drop(lock);
    wait_filed(&h, &id, "Filed after the restart");
    let lines = step_lines(&h, &id);
    assert_eq!(lines, [STARTED, STOPPED_IN_EXPLORE], "{lines:?}");
    assert_eq!(notes_of(&h, &id), [STOPPED_IN_EXPLORE]);
    assert_eq!(a.starts(&id), 1);
    assert!(h.transitions(&id).iter().any(|line| matches!(line.event, Some(Event::DecisionDone { .. }))));
}

/// `lazymkvctl decide --job` for a job with a map, relayed and run as `engine_tv.rs`' `relayed` runs it, prints the
/// `menu` key the engine's decide.json has.
#[test]
fn a_replay_reads_the_jobs_map() {
    let a = agent("whole-job-replay");
    let h = harness_with(&a, &[DISC[0], DISC[1], "command-relay"], true);
    let id = run_to_filed(&h);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    let (_, reply) = c.command(&["decide", "--job", &id, "--title", KEY]);
    assert_eq!(reply, Reply::Ok { id: Some(1), result: json!({"exit_code": 0}) });
    let ctl = h.spawns().into_iter().filter(|spawn| spawn.program.file_stem().is_some_and(|stem| stem == "lazymkvctl"));
    let words = ctl.last().expect("a lazymkvctl spawn").args;
    let at = words.iter().position(|word| word == "--menu").expect("the relay hands on the map");
    assert_eq!(Path::new(&words[at + 1]), h.job_dir(&id).join(FILE_NAME));
    let ctx = Ctx::for_test(&h.job_dir(&id));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &words, &mut out, &mut err);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()), "{words:?}");
    let replayed: Value = serde_json::from_slice(&out).unwrap();
    let own: Value = serde_json::from_str(&decide_text(&h, &id)).unwrap();
    assert!(own["menu"].is_object(), "{own}");
    assert_eq!(replayed["menu"], own["menu"]);
}

/// A restart after the map was made makes Decide's document again with the inputs read back; it holds the same map
/// and no run is started again.
#[test]
fn a_restart_after_the_map_keeps_the_map() {
    let a = agent("whole-job-restart");
    let h = harness_with(&a, &DISC, true);
    let id = start_job(&h);
    h.run_until("Decided");
    let first = decide_text(&h, &id);
    assert!(serde_json::from_str::<Value>(&first).unwrap()["menu"].is_object(), "{first}");
    h.restart();
    wait_filed(&h, &id, "Filed after the restart");
    assert!(job_log(&h, &id).contains(&format!("{KEY}: {READ_BACK}")), "{}", job_log(&h, &id));
    assert_eq!(decide_text(&h, &id), first);
    let lines = step_lines(&h, &id);
    assert_eq!(lines.iter().filter(|line| *line == STARTED).count(), 1, "{lines:?}");
    assert_eq!(a.starts(&id), 2);
}

/// A job cancelled while its agent waits: the runner ends, no note is posted, and the next job makes its map.
#[test]
fn a_cancelled_job_posts_no_note() {
    let a = agent("whole-job-cancelled");
    a.plan("explorer", &json!({"fault": "hang"}));
    let h = harness_with(&a, &DISC, true);
    let id = start_job(&h);
    wait_long(&h, "the agent's start", |_| a.starts(&id) == 1);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("cancel", json!({"job": id}));
    wait_long(&h, "the cancelled job's end", |h| h.state_of(&id).starts_with("Failed"));
    let end = job_home(&a.home, &id).join(END_FILE);
    wait_long(&h, "the runner's end record", |_| end.is_file());
    let lock = fs::OpenOptions::new().write(true).open(a.home.join("run.lock")).unwrap();
    assert!(lock.try_lock().is_ok(), "the runner still holds its lock");
    drop(lock);
    assert!(notes_of(&h, &id).is_empty(), "{:?}", h.record(&id).notes);
    assert_eq!(step_lines(&h, &id), [STARTED]);
    a.plan("explorer", &explorer_plan());
    c.ok("rip_again", json!({"job": id}));
    h.remove("tok0");
    let next = id.replace("-1", "-2");
    give_the_made_up_menu(&h, &next);
    h.insert("tok0", "movie-direct");
    wait_filed(&h, &next, "the next job filed");
    assert!(h.job_dir(&next).join(FILE_NAME).is_file());
    assert_eq!(a.starts(&next), 2);
}

// ---- The whole job with a runtime in the release's layout: nothing is set but the agent's command ----

/// The names in `folder`, in order; none when it is not there.
fn names_in(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut names: Vec<String> = entries.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// The step wrote `lines` and no other, the last of them is the job's note, and the job got no map.
fn assert_no_map(h: &Harness, id: &str, lines: &[&str]) {
    assert_eq!(step_lines(h, id), lines);
    assert_eq!(notes_of(h, id), lines[lines.len() - 1..]);
    assert!(!h.job_dir(id).join(FILE_NAME).exists());
}

#[test]
fn a_job_with_nothing_set_but_the_command_files_with_its_map() {
    let a = agent_v2("v2-map");
    let h = harness_with(&a, &DISC, true);
    let id = run_to_filed(&h);
    let lines = step_lines(&h, &id);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], STARTED);
    assert!(lines[1].starts_with("menu map: made in "), "{lines:?}");
    assert!(!has_note(&h, &id));

    let scratch = &a.m.scratch.0;
    let real = |path: &Path| real_path(path).unwrap().to_str().unwrap().to_string();
    let programs = scratch.join("rel").join("menu-runtime");
    let java = real(&scratch.join("java"));
    let plan: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join(PLAN_FILE)).unwrap()).unwrap();
    assert_eq!(plan["form"], "lazymkv menu agent job v2");
    assert_eq!(plan["launcher"], a.m.launcher().to_str().unwrap());
    assert_eq!(plan["java_home"], java.as_str());
    assert_eq!(plan["menu_work"], a.m.root().to_str().unwrap());
    assert_eq!(plan["java_version"], "1.8.0_471");

    let access = &a.release.as_ref().unwrap().access;
    let folder = real_path(&programs).unwrap();
    assert_eq!(*access.adds.lock().unwrap(), std::slice::from_ref(&folder));
    assert!(access.looks.lock().unwrap().iter().all(|looked| *looked == folder));

    let work = a.m.root();
    let calls = fs::read_to_string(work.join("fake-launch-calls.txt")).unwrap();
    assert!(calls.starts_with("setup\nlaunch\n"), "{calls}");
    let args = fs::read_to_string(work.join("fake-launch-args.txt")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    for pair in [["--programs", &real(&programs)], ["--work", &real(work)], ["--java-home", &java]] {
        assert!(args.windows(2).any(|words| words == pair), "{pair:?} in {args:?}");
    }

    let map: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join(FILE_NAME)).unwrap()).unwrap();
    assert_eq!(map["made"]["libbluray"], "1.5.0");
    assert_eq!(map["made"]["java"], "1.8.0_471");

    // The whole top level: no `kept`, no list `uncleaned.txt` and nothing else.
    assert_eq!(names_in(work), ["disc", "fake-launch-args.txt", "fake-launch-calls.txt", "run"]);
    assert_eq!(names_in(&work.join("disc")), Vec::<String>::new());
    assert_eq!(names_in(&work.join("run")), ["session.lock"]);
}

#[test]
fn no_java_8_gives_its_line_and_the_job_goes_on() {
    let off = agent_v2("v2-java-off");
    let without = harness_with(&off, &DISC, false);
    let plain = job_id(&without);
    without.insert("tok0", "movie-direct");
    wait_filed(&without, &plain, "Filed with the mode off");
    let mut a = agent_v2("v2-java");
    a.release.as_mut().unwrap().java = None;
    let h = harness_with(&a, &DISC, true);
    let id = run_to_filed(&h);
    assert_no_map(&h, &id, &["menu map: not made: no Java 8 was found: no Java was found"]);
    let plain_doc: Value = serde_json::from_str(&decide_text(&without, &plain)).unwrap();
    assert_eq!(with_mode_settings_off(&decide_text(&h, &id)), plain_doc);
}

#[test]
fn a_refused_profile_gives_its_line() {
    let a = agent_v2("v2-profile");
    fs::create_dir(a.m.root()).unwrap();
    fs::write(a.m.root().join("fake-launch.json"), json!({"setup": "fail"}).to_string()).unwrap();
    let h = harness_with(&a, &DISC, true);
    let id = run_to_filed(&h);
    let line = "menu map: not made: set-up: the container profile could not be made \
                (call=CreateAppContainerProfile error=5)";
    assert_no_map(&h, &id, &[STARTED, line]);
}

#[test]
fn a_first_session_the_launcher_fails_names_its_cause() {
    let a = agent_v2("v2-first");
    let h = harness_with(&a, &DISC, true);
    let id = job_id(&h);
    let mut menu: Value = serde_json::from_str(&made_up_menu()).unwrap();
    menu["fault"] = json!("late-setup");
    give_menu(&h, &id, menu.to_string());
    h.insert("tok0", "movie-direct");
    wait_filed(&h, &id, "Filed");
    let line = "menu map: not made: first-session: the menu runtime did not play a first session \
                (cause=setup rc=70 call=CreateProcessAsUserW error=267)";
    assert_no_map(&h, &id, &[STARTED, line]);
}

#[test]
fn a_tree_without_a_runtime_says_none_was_found() {
    let a = agent_v2("v2-none");
    fs::remove_dir_all(a.m.scratch.0.join("rel").join("menu-runtime")).unwrap();
    let h = harness_with(&a, &DISC, true);
    let id = run_to_filed(&h);
    assert_no_map(&h, &id, &["menu map: not made: no menu runtime was found"]);
}
