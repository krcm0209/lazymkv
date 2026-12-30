//! The busy job of packaging/installer/busy-job (the installer's plan, part 5; IN-R4): a prepared job that keeps an
//! engine at work for minutes on a PC without a drive, MakeMKV or a network. The install test lays it down to see how
//! Setup meets an engine that is at work. These tests hold its files to what this version writes, reads and does.

mod common;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use std::{env, fs, thread};

use common::setup::setup_stop;
use common::{ctl_as, job_log, limits};
use lazymkv_core::disc::disc;
use lazymkv_core::job::State;
use lazymkv_core::lookup::LookupInputs;
use lazymkv_core::plan::movie::LibraryFacts;
use lazymkv_core::plan::{plan, PlanInputs, PlannedTitle};
use lazymkv_core::record::{JobRecord, TitleRecord, JOB_FORMAT};
use lazymkv_core::robot::parse;
use lazymkv_core::settings::Settings;
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

/// The job's ID, which the install test names too.
const ID: &str = "0000000000000000000000000000c1c1-1";

/// The fingerprint in the ID.
const FINGERPRINT: &str = "0000000000000000000000000000C1C1";

const RENEW: &str = "the record of a job has changed, so packaging/installer/busy-job/state.json is an old one: run \
                     `LAZYMKV_RENEW_BUSY_JOB=1 cargo test -p fake-tools --test busy_job this_version_writes`, look at \
                     the difference and commit it";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// The path of the busy job's file `name` in the repository.
fn path_of(name: &str) -> PathBuf {
    repository().join("packaging").join("installer").join("busy-job").join(name)
}

fn text_of(name: &str) -> String {
    let path = path_of(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn on_disk(name: &str) -> Value {
    serde_json::from_str(&text_of(name)).unwrap()
}

/// The keys of the job's titles: t01 to t20.
fn keys() -> impl Iterator<Item = String> {
    (1..=20).map(|n| format!("t{n:02}"))
}

/// The record of the busy job, made as the engine's own tests make one (`plan_of` and `record_of` in the engine's
/// pace/tests.rs): a plan of the made-up disc `movie-direct`, whose one title is there 20 times.
fn busy_record() -> JobRecord {
    let scan = fs::read_to_string(repository().join("corpus/scenarios/movie-direct/scan.txt")).unwrap();
    let mut plan = plan(&PlanInputs {
        disc: &disc(&parse(&scan)).unwrap(),
        fingerprint: Some(FINGERPRINT),
        disc_id: None,
        lookups: LookupInputs::default(),
        remembered: None,
        overrides: None,
        earlier: None,
        sessions: &[],
        library: &LibraryFacts::default(),
        settings: &Settings::default(),
    })
    .unwrap();
    let first = plan.titles.remove(0);
    plan.titles = keys().map(|key| PlannedTitle { key, ..first.clone() }).collect();
    JobRecord {
        format: JOB_FORMAT.to_string(),
        id: ID.to_string(),
        fingerprint: FINGERPRINT.to_string(),
        disc_id: None,
        drive: "tok0".to_string(),
        created_unix: 1,
        updated_unix: 1,
        state: State::Inspecting,
        message: None,
        rip_again: false,
        profile: "job.mmcp.xml".to_string(),
        titles: plan.titles.iter().map(title_of).collect(),
        plan: Some(plan),
        filed_unix: None,
        collisions: Vec::new(),
        notes: Vec::new(),
        tuning_copy: None,
        rip_deleted_unix: None,
        copy_read_failures: 0,
        titles_read: 0,
        unread: false,
    }
}

fn title_of(planned: &PlannedTitle) -> TitleRecord {
    TitleRecord {
        key: planned.key.clone(),
        scan_title: planned.title,
        rip_index: None,
        attempts: 0,
        verified: false,
        verify_failures: 0,
        read_errors: Vec::new(),
        rip_reviews: Vec::new(),
        decision: None,
        filed: None,
        in_library: None,
        rip_started_ms: None,
        copy_index: None,
        read_failures: 0,
        left_out: None,
    }
}

/// The job's `ffprobe` in `folder`: on Windows its own ffprobe.cmd, which waits a minute before each answer.
#[cfg(windows)]
fn slow_ffprobe(folder: &Path) -> PathBuf {
    let copy = folder.join("ffprobe.cmd");
    fs::write(&copy, text_of("ffprobe.cmd")).unwrap();
    copy
}

/// The job's `ffprobe` in `folder`: where no .cmd runs, a stand-in that never answers.
#[cfg(not(windows))]
fn slow_ffprobe(folder: &Path) -> PathBuf {
    let copy = folder.join("ffprobe");
    common::copy_settled(env!("CARGO_BIN_EXE_fake-tool"), &copy);
    fs::write(folder.join("ffprobe.json"), r#"{"responses":[{"args_contain":[],"hang_after_line":0}]}"#).unwrap();
    copy
}

/// An engine that is at work on the busy job, and the job's ID. The files are laid down as the install test does it,
/// with folders of the harness in place of those in `C:\lazymkv-ci`. A tool may run for 120 s, as in a real engine.
fn laid_down() -> (Rc<Harness>, String) {
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], json!({}));
    h.set_limits(limits(|limits| limits.header = Duration::from_secs(120)));
    let folder = h.tools().join("busy-job");
    fs::create_dir(&folder).unwrap();
    let ffprobe = slow_ffprobe(&folder);
    let mut settings = on_disk("settings.json");
    settings["staging_root"] = json!(h.staging());
    settings["movies_root"] = json!(h.library());
    settings["tool_paths"]["ffprobe"] = json!(ffprobe);
    let job = h.job_dir(ID);
    fs::create_dir_all(&job).unwrap();
    fs::write(job.join("settings.json"), settings.to_string()).unwrap();
    fs::write(job.join("state.json"), text_of("state.json")).unwrap();
    for key in keys() {
        let title = h.staging().join(ID).join("rip").join(key);
        fs::create_dir_all(&title).unwrap();
        fs::write(title.join("title.mkv"), "").unwrap();
    }
    h.restart();
    h.wait("the job's ffprobe runs", |h| h.spawns().iter().any(|spawn| spawn.program == ffprobe));
    (Rc::new(h), ID.to_string())
}

/// With LAZYMKV_RENEW_BUSY_JOB=1 it writes the file instead of comparing it.
#[test]
fn the_busy_job_is_what_this_version_writes() {
    let record = busy_record();
    if env::var_os("LAZYMKV_RENEW_BUSY_JOB").is_some_and(|value| value == "1") {
        fs::write(path_of("state.json"), serde_json::to_string_pretty(&record).unwrap() + "\n").unwrap();
        return;
    }
    assert_eq!(on_disk("state.json"), serde_json::to_value(record).unwrap(), "{RENEW}");
}

#[test]
fn the_busy_jobs_settings_are_read_without_a_problem() {
    let (settings, problems) = Settings::from_json(&text_of("settings.json")).unwrap();
    assert_eq!(problems, []);
    assert_eq!(settings.staging_root.as_deref(), Some(r"C:\lazymkv-ci\staging"));
    assert_eq!(settings.movies_root.as_deref(), Some(r"C:\lazymkv-ci\library"));
    assert_eq!(settings.tool_paths.ffprobe.as_deref(), Some(r"C:\lazymkv-ci\ffprobe.cmd"));
}

/// On Windows with the real ffprobe.cmd, elsewhere with fake-tool, which hangs in its place.
#[test]
fn the_busy_job_keeps_an_engine_at_work() {
    let (h, id) = laid_down();
    for _ in 0..2 {
        assert_eq!(setup_stop(&h, &[]).0, 3, "{}", job_log(&h, &id));
        assert_eq!(h.state_of(&id), "Inspecting");
        thread::sleep(Duration::from_secs(5));
    }
    assert_eq!(ctl_as(&h, &["cancel", &id], b"", false).0, 0);
    h.wait("the step ended", |h| h.state_of(&id) == "Failed");
    assert_eq!(setup_stop(&h, &[]).0, 0, "nothing holds it any more");
}
