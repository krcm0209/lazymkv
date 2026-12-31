//! The disc phase on stand-ins, from arrival to eject (design parts 5.4 to 5.6, 5.8).

mod common;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{
    copy_only, end_hangs_after_10_s, hanging, header_answer, hold_without_watchdogs, ident_of, more_subtitles, wait_taken,
    write_header, Client, PARTIAL_HEADER, RAW_HEADER,
};
use lazymkv_clients::record_url;
use lazymkv_core::ipc::MAKEMKV_STAYS;
use lazymkv_core::job::{Action, Event, Failure, FailureClass, Held, NotifyEvent, OutputCause, State, Tool, WaitReason};
use lazymkv_core::record::Transition;
use lazymkv_tools::makemkv::{COPY_SHARE_LOST, RIP_SILENT};
use lazymkv_tools::Limits;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::IdentityStep;
use lazymkv_core::plan::Mode;
use lazymkv_core::review::{Note, ReviewReason};
use lazymkv_engine::testkit::{ci_factor, patient_limits, Harness};
use lazymkv_engine::SHARE_CHECK_MINUTES;
use lazymkv_platform::{Host, Reach, Spawn};
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

/// A clock reading a minute and 1.25 s after the harness's start, 1_792_800_000_000 ms: `2026-10-24 00:01:01.250` read
/// as UTC (PR #14 review round 1, R20).
const LATER: u64 = 1_792_800_061_250;

fn harness(variants: &[&str], settings: Value) -> Harness {
    let mut scenarios = vec!["movie-direct"];
    scenarios.extend_from_slice(variants);
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings)
}

fn run_to(h: &Harness, state: &str) -> String {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    // A persisted transition into `state`, not the current state: from Task 24 on a job moves past Ejected at once.
    h.wait(state, |h| h.transitions(&id).iter().any(|line| line.new.as_str() == state));
    id
}

fn json_of(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))).unwrap()
}

fn runs(h: &Harness, stem: &str, response: &str) -> u64 {
    fs::read(h.tools().join(format!("{stem}.calls.json")))
        .map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap()[response].as_u64().unwrap_or(0))
        .unwrap_or(0)
}

fn events(h: &Harness, id: &str) -> Vec<Event> {
    h.transitions(id).into_iter().filter_map(|line| line.event).collect()
}

fn root(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

#[test]
fn a_movie_disc_reaches_ejected_with_its_recording() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Ejected");
    let dir = h.job_dir(&id);
    h.wait("lookups answered", |h| fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).map(|t| t.lines().count() == 4).unwrap_or(false));
    for file in ["meta.json", "files.json", "nav/BDMV/index.bdmv", "nav/BDMV/PLAYLIST/00800.mpls", "nav/BDMV/META/DL/bdmt_eng.xml",
        "drive-list.txt", "scan.txt", "job.mmcp.xml", "settings.json", "thediscdb-hash.json", "thediscdb-discid.json",
        "tmdb.json", "tmdb-search.json", "tmdb-record.json", "lookup-status.txt", "t00-00800/rip.txt",
        "t00-00800/header.json", "t00-00800/rip-summary.json"] {
        assert!(dir.join(file).is_file(), "{file}");
    }
    assert!(!dir.join("nav/AACS").exists());
    for run in ["drive-list.txt", "scan.txt", "t00-00800/rip.txt", "t00-00800/header.json"] {
        for suffix in [".stderr", ".timing.jsonl", ".exit.json"] {
            assert!(dir.join(format!("{run}{suffix}")).is_file(), "{run}{suffix}");
        }
    }
    let summary = json_of(&dir.join(KEY).join("rip-summary.json"));
    assert_eq!(
        (&summary["ok"], &summary["result"], &summary["slug"], &summary["label"], &summary["title"], &summary["profile"], &summary["bytes"]),
        (&json!(true), &json!("ok"), &json!(id), &json!(KEY), &json!(0), &json!("job.mmcp.xml"), &json!(16))
    );
    assert!(summary.get("rip_index").is_none());
    assert_eq!(fs::read(h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv")).unwrap(), b"lazymkv-test-mkv");
    let record = h.record(&id);
    assert_eq!(record.plan.unwrap().mode, Mode::Direct);
    let title = &record.titles[0];
    assert_eq!((title.key.as_str(), title.scan_title, title.attempts, title.verified), (KEY, 0, 1, true));
    assert!(title.rip_reviews.is_empty());
}

/// FM-11: the rip is checked with `ffprobe` alone, whose answer stays in the title's folder as `header.json`.
#[test]
fn a_rip_is_checked_with_ffprobe() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Filed");
    h.settle();
    let title = h.job_dir(&id).join(KEY);
    assert_eq!(json_of(&title.join("header.json")), json_of(&h.tools().join("header-raw.json")));
    assert!(!title.join("mkvmerge.json").exists());
    let spawns = h.spawns();
    let has = |spawn: &Spawn, needle: &str| spawn.args.iter().any(|arg| arg.contains(needle));
    let at = |what: &str, found: &dyn Fn(&Spawn) -> bool| {
        spawns.iter().position(found).unwrap_or_else(|| panic!("no {what}: {spawns:?}"))
    };
    let check = at("check of the rip", &|spawn| has(spawn, "stream_disposition") && has(spawn, "title_t00.mkv"));
    let look = at("look at the streams", &|spawn| has(spawn, "-show_streams"));
    let remux = at("remux", &|spawn| common::REMUX.iter().all(|needle| has(spawn, needle)));
    assert!(check < look && look < remux, "{check} {look} {remux}: {spawns:?}");
}

/// R23.7 with Ruling W16 (design parts 4.6, 7.1): `started` is the rip's recorded start in phase 0's local-time form,
/// between `bytes` and `elapsed_s`. FakeHost's clock, 1_792_800_000 s, read as UTC is 2026-10-24 00:00:00.000; the
/// harness's `local_date` stays 2026-10-23, since the fake's date is a setting and `started` is its clock read as UTC.
/// The clock moves to `LATER` as the rip's tool starts (only the rip's arguments hold both `disc:` and the title key),
/// so a start read after the rip, or a summary that reads the clock at VerifyFile, would say 00:01:01.250.
#[test]
fn the_rip_summary_has_started_from_the_rip_start_between_bytes_and_elapsed_s() {
    let h = harness(&[], json!({}));
    let host = Arc::clone(h.host());
    h.on_spawn(&["disc:", KEY], move || host.set_now_ms(LATER));
    let id = run_to(&h, "Ejected");
    assert_eq!(h.host().now_ms(), LATER);
    let summary = json_of(&h.job_dir(&id).join(KEY).join("rip-summary.json"));
    let keys: Vec<&str> = summary.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["ok", "result", "slug", "label", "title", "profile", "bytes", "started", "elapsed_s", "exit_code",
        "files", "dest", "cache_mb"]);
    assert_eq!(summary["started"], json!("2026-10-24 00:00:00.000"));
    assert_eq!(h.record(&id).titles[0].rip_started_ms, Some(1_792_800_000_000));
}

/// R23.4 with Ruling W16: the rip's start is persisted with TitleRipped, before VerifyFile writes rip-summary.json, so
/// a restart there finds it in state.json, and the record keeps the first start across the restart. A restart in
/// Ripping rips the title again (`resume`, core/src/job.rs:742), and that rip posts its own start, read from the clock
/// the test moved to `LATER` while the engine was stopped, which the summary takes; a stale start would say
/// 00:00:00.000. The first rip, moved aside, never got a summary.
#[test]
fn a_restart_between_rip_and_verify_keeps_started() {
    let h = harness(&[], json!({}));
    h.insert("tok0", "movie-direct");
    h.run_until_event("TitleRipped", |event| matches!(event, Event::TitleRipped));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    let key_dir = h.job_dir(&id).join(KEY);
    assert!(!key_dir.join("rip-summary.json").exists());
    assert_eq!(h.record(&id).titles[0].rip_started_ms, Some(1_792_800_000_000));
    h.host().set_now_ms(LATER);
    h.restart();
    h.run_until("Ejected");
    assert_eq!(json_of(&key_dir.join("rip-summary.json"))["started"], json!("2026-10-24 00:01:01.250"));
    assert!(!key_dir.join("attempt-1").join("rip-summary.json").exists());
    let record = h.record(&id);
    assert_eq!((record.titles[0].attempts, record.titles[0].rip_started_ms), (2, Some(LATER)));
}

#[test]
fn job_mmcp_xml_carries_the_all_tracks_selection_and_a_job_unique_name() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Ejected");
    let xml = fs::read_to_string(h.job_dir(&id).join("job.mmcp.xml")).unwrap();
    assert!(xml.contains(&format!("<name lang=\"eng\">lazymkv-{id}</name>")));
    assert_eq!(xml.matches("defaultSelection=\"+sel:all,-sel:mvcvideo,=100:all\"").count(), 2);
}

#[test]
fn the_drive_listing_runs_again_before_every_makemkvcon_call() {
    let h = harness(&[], json!({}));
    h.settle();
    let before = runs(&h, "makemkvcon64", "0");
    run_to(&h, "Ejected");
    assert_eq!(runs(&h, "makemkvcon64", "0"), before + 2);
    assert_eq!((runs(&h, "makemkvcon64", "1"), runs(&h, "makemkvcon64", "2")), (1, 1));
}

#[test]
fn a_1009_on_the_first_scan_switches_every_later_call_to_fallback_mmcp_xml() {
    let h = harness(&["movie-direct-fallback"], json!({}));
    let id = run_to(&h, "Ejected");
    let dir = h.job_dir(&id);
    let xml = fs::read_to_string(dir.join("fallback.mmcp.xml")).unwrap();
    assert_eq!(xml.matches("defaultSelection=\"+sel:all,-sel:mvcvideo\"").count(), 2);
    assert!(xml.contains(&format!("<name lang=\"eng\">lazymkv-{id}</name>")));
    assert_eq!(h.record(&id).profile, "fallback.mmcp.xml");
    assert_eq!(json_of(&dir.join(KEY).join("rip-summary.json"))["profile"], json!("fallback.mmcp.xml"));
    assert_eq!((runs(&h, "makemkvcon64", "1"), runs(&h, "makemkvcon64", "2"), runs(&h, "makemkvcon64", "3")), (1, 1, 1));
    assert!(fs::read_to_string(dir.join("job.log")).unwrap().contains("Failed to load profile"));
}

#[test]
fn a_1009_on_both_scans_fails_scan_failed_unknown_quoting_makemkv() {
    let h = harness(&["movie-direct-fallback-twice"], json!({}));
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Fingerprinted) });
    assert!(record.message.unwrap().contains("Failed to load profile"));
    assert_eq!(runs(&h, "makemkvcon64", "1"), 2);
    assert!(!h.job_dir(&id).join(KEY).exists());
}

/// The copy scenarios stacked on movie-direct (T36-E16): the copy plan, the copy, then `variant` when given, with
/// `copy_only`'s settings, so the plan is in copy mode (T34-R4).
fn copy_harness(variant: Option<&str>) -> Harness {
    let mut scenarios = vec!["movie-direct-copy-plan", "movie-direct-copy"];
    scenarios.extend(variant);
    harness(&scenarios, copy_only())
}

/// The job ID of the disc movie-direct, before it is inserted.
fn movie_id(h: &Harness) -> String {
    format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase())
}

/// Waits until the copy job `id` has ended its disc phase, and asserts that it ended held after its copy
/// (`NeedsReview { held: AfterCopy }`, the hold the engine feeds once the job is Ejected after its copy, T36-R24).
fn wait_copied(h: &Harness, id: &str) {
    h.wait("held after the copy", |h| h.state_of(id) == "NeedsReview");
    h.settle();
    assert_eq!(h.record(id).state, State::NeedsReview { held: Held::AfterCopy });
}

/// Inserts movie-direct and waits until its copy job has ended its disc phase (`wait_copied`): the job's ID.
fn copied(h: &Harness) -> String {
    h.insert("tok0", "movie-direct");
    let id = movie_id(h);
    wait_copied(h, &id);
    id
}

/// Waits until the copy's scan (response 3 of movie-direct-copy) hangs, as `hanging` made it (`wait_taken`).
fn wait_scan_hangs(h: &Harness) {
    wait_taken(h, "3");
}

/// The files under `dir`, each with its length and modification time, sorted.
fn files_under(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files_under(&path));
        } else {
            let meta = fs::metadata(&path).unwrap();
            found.push((path.display().to_string(), meta.len(), meta.modified().unwrap()));
        }
    }
    found.sort();
    found
}

/// T34-R4, T36-R5: a plan in copy mode is planned as such, so the job goes on to its copy.
#[test]
fn a_copy_plan_is_planned_as_a_copy() {
    let h = copy_harness(None);
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    h.wait("Copying", |h| h.transitions(&id).iter().any(|line| line.new == State::Copying));
    let lines = h.transitions(&id);
    let planned = lines.iter().find(|line| line.event == Some(Event::PlanDone { mode: Mode::Copy }));
    assert_eq!(planned.map(|line| line.new.clone()), Some(State::Planned { mode: Mode::Copy }), "{lines:?}");
    assert_eq!(h.record(&id).plan.unwrap().mode, Mode::Copy);
}

/// Design part 10, T36-R11: a plan in copy mode copies the disc whole into `<staging>\<job id>\backup\`, scans the copy
/// and is held after the copy. `backup.txt` and `copy-scan.txt` are in the job folder, both offered titles have their
/// index in the copy's scan, and the disc phase's end was told.
#[test]
fn a_copy_plan_copies_the_disc_and_is_held_after_the_copy() {
    let h = copy_harness(None);
    let id = copied(&h);
    let states: Vec<String> = h.transitions(&id).iter().map(|line| line.new.as_str().to_string()).collect();
    let mut at = 0;
    for state in ["Planned", "Copying", "RipVerified", "Ejected", "NeedsReview"] {
        let found = states[at..].iter().position(|seen| seen == state);
        at += found.unwrap_or_else(|| panic!("no {state} after {:?} in {states:?}", &states[..at])) + 1;
    }
    let dir = h.job_dir(&id);
    for file in ["backup.txt", "copy-scan.txt"] {
        assert!(dir.join(file).is_file(), "{file}");
    }
    assert!(h.staging().join(&id).join("backup").join("BDMV").join("index.bdmv").is_file());
    let record = h.record(&id);
    assert_eq!(record.plan.as_ref().unwrap().mode, Mode::Copy);
    let indexes: Vec<(&str, Option<u32>)> =
        record.titles.iter().map(|title| (title.key.as_str(), title.copy_index)).collect();
    assert_eq!(indexes, [("t00-00800", Some(0)), ("t01-00801", Some(1))]);
    assert!(h.notifications().iter().any(|sent| sent.event == NotifyEvent::DiscDone));
    assert_eq!(h.ejector().calls(), ["tok0"]);
}

/// T36-E9: the copy's scan lists title 0 under the playlist it found equal to the disc's (`MSG:3309`), and the title is
/// matched through it.
#[test]
fn a_title_the_copy_lists_under_its_equal_playlist_is_matched() {
    let h = copy_harness(Some("movie-direct-copy-twin"));
    let id = copied(&h);
    let record = h.record(&id);
    let indexes: Vec<(&str, Option<u32>)> =
        record.titles.iter().map(|title| (title.key.as_str(), title.copy_index)).collect();
    assert_eq!(indexes, [("t00-00800", Some(0)), ("t01-00801", Some(1))]);
}

/// Design part 10: the copy is scanned while the disc is still in: the scan of `file:` runs before any Eject is in
/// the job's transitions, and the eject comes with CopyDone.
#[test]
fn the_copy_is_scanned_before_the_disc_is_ejected() {
    let h = copy_harness(None);
    let id = movie_id(&h);
    let lines = h.job_dir(&id).join("transitions.jsonl");
    let ejected_before = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&ejected_before);
    h.on_spawn(&["info", "file:"], move || {
        let text = fs::read_to_string(&lines).unwrap();
        let eject = text.lines().any(|line| {
            let line: Transition = serde_json::from_str(line).unwrap();
            line.actions.contains(&Action::Eject) || line.event == Some(Event::Ejected)
        });
        *seen.lock().unwrap() = Some(eject);
    });
    let id = copied(&h);
    assert_eq!(*ejected_before.lock().unwrap(), Some(false), "the copy's scan ran, and before any eject");
    let lines = h.transitions(&id);
    let done = lines.iter().position(|line| matches!(line.event, Some(Event::CopyDone { .. }))).unwrap();
    let ejected = lines.iter().position(|line| line.event == Some(Event::Ejected)).unwrap();
    assert!(done < ejected, "{lines:?}");
    assert_eq!(lines[done].actions, [Action::Eject]);
    assert!(lines[..done].iter().all(|line| !line.actions.contains(&Action::Eject)), "{lines:?}");
}

/// Review focus 1 (T36-R11): an engine stopped while the copy's scan runs keeps the complete copy at the restart: it
/// is scanned again, not copied again, and the copy's files are the first run's.
#[test]
fn a_finished_copy_is_not_emptied_at_a_restart() {
    let h = copy_harness(None);
    hold_without_watchdogs(&h);
    let answers = fs::read_to_string(h.tools().join("makemkvcon64.json")).unwrap();
    fs::write(h.tools().join("makemkvcon64.json"), hanging(&h, "file:", 3)).unwrap();
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_scan_hangs(&h);
    let copy = h.staging().join(&id).join("backup");
    let files = files_under(&copy);
    assert!(files.iter().any(|(path, _, _)| path.ends_with("index.bdmv")), "{files:?}");
    fs::write(h.tools().join("makemkvcon64.json"), answers).unwrap();
    h.restart();
    wait_copied(&h, &id);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "one backup run");
    assert_eq!(files_under(&copy), files);
    let resumed = h.transitions(&id).into_iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    assert_eq!(resumed.unwrap().actions, [Action::EmptyCopyDirectory, Action::CopyDisc]);
    assert!(h.record(&id).titles.iter().all(|title| title.copy_index.is_some()));
}

/// Review focus 1, fix round 1 of Task 7: a complete copy whose folder cannot be seen because the staging share does
/// not answer at the restart is neither deleted nor copied again, and its `backup.txt` is kept: the job waits for the
/// share, and once the share answers and shows the copy again, the copy is scanned, not copied.
#[test]
fn a_complete_copy_on_a_staging_share_that_does_not_answer_is_kept() {
    let h = copy_harness(None);
    hold_without_watchdogs(&h);
    let answers = fs::read_to_string(h.tools().join("makemkvcon64.json")).unwrap();
    fs::write(h.tools().join("makemkvcon64.json"), hanging(&h, "file:", 3)).unwrap();
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_scan_hangs(&h);
    let copy = h.staging().join(&id).join("backup");
    let files = files_under(&copy);
    let output = fs::read(h.job_dir(&id).join("backup.txt")).unwrap();
    fs::write(h.tools().join("makemkvcon64.json"), answers).unwrap();
    // The share does not answer, so its folder shows nothing of the copy.
    let aside = h.staging().join("copy-while-the-share-is-down");
    let staging = root(h.staging());
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    fs::rename(&copy, &aside).unwrap();
    h.restart();
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Copying) });
    assert_eq!(fs::read(h.job_dir(&id).join("backup.txt")).unwrap(), output);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "no second backup run");
    fs::rename(&aside, &copy).unwrap();
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_copied(&h, &id);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "one backup run");
    assert_eq!(files_under(&copy), files);
}

/// Review focus 1, fix round 2 of Task 7: at the restart the staging share refuses the copy's folder until `reach`
/// connects, as on Windows when the session's access is refused and lazymkv's stored credential connects. The share
/// is asked before the copy's `BDMV` is looked at, so the complete copy is seen, kept and not copied again.
#[test]
fn a_complete_copy_refused_until_the_share_is_reached_is_kept() {
    let h = copy_harness(None);
    hold_without_watchdogs(&h);
    let answers = fs::read_to_string(h.tools().join("makemkvcon64.json")).unwrap();
    fs::write(h.tools().join("makemkvcon64.json"), hanging(&h, "file:", 3)).unwrap();
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_scan_hangs(&h);
    let copy = h.staging().join(&id).join("backup");
    let files = files_under(&copy);
    fs::write(h.tools().join("makemkvcon64.json"), answers).unwrap();
    // Until `reach` connects, the folder shows nothing of the copy.
    let aside = h.staging().join("copy-until-reached");
    fs::rename(&copy, &aside).unwrap();
    let gate = h.shares().stall(&root(h.staging()));
    h.restart();
    assert!(gate.wait_for_caller(Duration::from_secs(10)), "the share is reached");
    fs::rename(&aside, &copy).unwrap();
    gate.release();
    wait_copied(&h, &id);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "one backup run");
    assert_eq!(files_under(&copy), files);
}

/// Spec 6.3, T36-R11: an engine stopped during the copy finds the copy cut short at the restart: its folder is emptied
/// and the disc is copied again.
#[test]
fn a_copy_cut_short_is_emptied_and_copied_again_at_a_restart() {
    let h = copy_harness(Some("movie-direct-copy-hang"));
    hold_without_watchdogs(&h);
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_taken(&h, "2");
    let copy = h.staging().join(&id).join("backup");
    fs::write(copy.join("left-by-the-cut-copy.bin"), b"partial").unwrap();
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy/makemkvcon64.json");
    fs::copy(base, h.tools().join("makemkvcon64.json")).unwrap();
    h.restart();
    wait_copied(&h, &id);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 2, "two backup runs");
    assert!(!copy.join("left-by-the-cut-copy.bin").exists());
    assert!(copy.join("BDMV").join("index.bdmv").is_file());
    let resumed = h.transitions(&id).into_iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    assert_eq!(resumed.unwrap().actions, [Action::EmptyCopyDirectory, Action::CopyDisc]);
}

/// Sentence 10, the detail of the note `direct_mode_fallback`.
const FALLBACK_NOTE: &str = "the whole-disc copy could not be used, so the job switched to direct mode for its most \
                             likely titles (spec 6.3); job.log says why";

/// Sentence 4, the failure of a copy that cannot be used when the plan has no title to rip directly (Z28).
const NO_TITLE_TO_RIP: &str = "the copy of the disc could not be scanned, and the plan has no title to rip directly: \
                               the copy is kept and the disc is left in";

/// The copy scenarios with `variant` laid on, as `copy_harness`, but with `direct_candidates_max` at `max`: the copy
/// plan's two candidates are more than one, so it stays in copy mode, and its fallback rips the first title.
fn fallback_harness(variant: &str, max: u32) -> Harness {
    let mut settings = copy_only();
    settings["direct_candidates_max"] = json!(max);
    harness(&["movie-direct-copy-plan", "movie-direct-copy", variant], settings)
}

fn job_log_of(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// Waits until the job `id` has reached Ejected after a direct rip, not after a copy.
fn wait_ripped_directly(h: &Harness, id: &str) {
    let ejected = State::Ejected { after_copy: false };
    h.wait("Ejected after a direct rip", |h| h.transitions(id).iter().any(|line| line.new == ejected));
    h.settle();
}

/// Asserts that the record of `id` holds the fallback of T36-R15: a Direct plan of the copy plan's first title, its
/// one title record with no index in the copy's scan, and the note with sentence 10.
fn assert_fell_back(h: &Harness, id: &str) {
    let record = h.record(id);
    let plan = record.plan.as_ref().unwrap();
    let keys: Vec<&str> = plan.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!((plan.mode, keys), (Mode::Direct, vec![KEY]));
    let titles: Vec<(&str, Option<u32>)> =
        record.titles.iter().map(|title| (title.key.as_str(), title.copy_index)).collect();
    assert_eq!(titles, [(KEY, None)]);
    let note = record.notes.iter().find(|noted| noted.note == Note::DirectModeFallback);
    assert_eq!(note.map(|noted| noted.detail.as_str()), Some(FALLBACK_NOTE), "{:?}", record.notes);
}

/// Z20, T36-R15, spec 6.3 step 6a: a copy whose scan fails takes the fallback: the plan is cut to its first
/// `direct_candidates_max` titles in direct mode, the note says so, job.log gives sentence 5, the complete copy is
/// kept, and the title is ripped from the disc as a Direct job's is.
#[test]
fn a_copy_whose_scan_fails_rips_the_most_likely_titles_directly() {
    let h = fallback_harness("movie-direct-copy-scan-crash", 1);
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_ripped_directly(&h, &id);
    let lines = h.transitions(&id);
    assert!(lines.iter().any(|line| line.event == Some(Event::PlanDone { mode: Mode::Copy })), "{lines:?}");
    let fell = lines.iter().find(|line| line.new == State::Planned { mode: Mode::Direct }).unwrap();
    assert_eq!(fell.event, Some(Event::CopyDone { scan_listed_titles: false, hash_errors: false }));
    assert_fell_back(&h, &id);
    let log = job_log_of(&h, &id);
    let fell_back = "the copy's scan ended without MSG:5011 and a TCOUNT line: direct mode for 1 titles";
    assert!(log.contains(fell_back), "{log}");
    assert!(h.staging().join(&id).join("backup").join("BDMV").join("index.bdmv").is_file(), "the copy stays");
    assert!(h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv").is_file());
    let spawns = h.spawns();
    let holds = |args: &[String], word: &str| args.iter().any(|arg| arg == word);
    let rips = spawns.iter().filter(|spawn| holds(&spawn.args, "mkv") && holds(&spawn.args, "disc:0"));
    assert_eq!(rips.count(), 1, "{spawns:?}");
    assert_eq!((runs(&h, "makemkvcon64", "4"), runs(&h, "makemkvcon64", "5")), (0, 0), "nothing extracted");
}

/// Z28, T36-R15: a copy whose scan fails with nothing to fall back to (`direct_candidates_max` 0) fails as Unknown from
/// Copying with sentence 4, leaves the disc in and keeps the complete copy. A retry empties nothing and scans the copy
/// again without copying the disc again.
#[test]
fn a_plan_with_no_candidate_fails_with_its_copy_kept() {
    let h = copy_harness(Some("movie-direct-copy-scan-crash"));
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Copying) });
    assert_eq!(record.message.as_deref(), Some(NO_TITLE_TO_RIP));
    assert!(h.ejector().calls().is_empty(), "the disc is left in");
    let copy = h.staging().join(&id).join("backup");
    let files = files_under(&copy);
    assert!(copy.join("BDMV").join("index.bdmv").is_file(), "the copy is kept");
    let mut c = common::Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    let failed = |h: &Harness| h.transitions(&id).iter().filter(|line| line.new.as_str() == "Failed").count();
    h.wait("the retry's failure", |h| failed(h) == 2);
    h.settle();
    let retried = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::Retry));
    assert_eq!(retried.unwrap().actions, [Action::EmptyCopyDirectory, Action::CopyDisc]);
    let log = job_log_of(&h, &id);
    assert_eq!(log.matches("run backup.txt:").count(), 1, "{log}");
    assert_eq!(log.matches("run copy-scan.txt:").count(), 2, "{log}");
    assert_eq!(files_under(&copy), files);
    assert!(h.ejector().calls().is_empty(), "the disc is left in");
}

/// The reason the copy of `movie-direct-copy-read-errors` fails with.
const COPY_FAILED: &str = "the copy failed (MSG:5069): Backup failed";

/// The job.log line of a copy that failed on read errors with `reason`.
fn unread_line(reason: &str) -> String {
    format!("the copy failed on a read error: {reason}")
}

/// Inserts movie-direct, waits until its job is Failed and settles, and asserts that the job ended on its copy's first
/// read failure, with `reason` in job.log: the failure counted, the disc ejected once, `failed` alone sent, with the
/// message that the disc could not be copied (PU5-R11), and the removal the eject caused not fed. The job's ID.
fn copy_unread(h: &Harness, reason: &str) -> String {
    h.insert("tok0", "movie-direct");
    let id = movie_id(h);
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Copying) });
    let message = "the disc could not be copied; the disc was ejected; clean it and put it in again";
    assert_eq!(record.message.as_deref(), Some(message));
    assert_eq!(record.copy_read_failures, 1);
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let failure = Failure { class: FailureClass::MediaReadError, output: None };
    let lines = h.transitions(&id);
    let [.., failed, ejected] = lines.as_slice() else { panic!("{lines:?}") };
    assert_eq!(failed.event, Some(Event::CopyFailed { failure, second: false }));
    assert_eq!((&failed.new, failed.actions.as_slice()), (&State::Copying, &[Action::Eject][..]));
    assert_eq!(ejected.event, Some(Event::Ejected));
    let sent: Vec<(NotifyEvent, String)> = h.notifications().into_iter().map(|n| (n.event, n.message)).collect();
    let told = NotifyEvent::Failed { class: FailureClass::MediaReadError };
    let words = format!(
        "Synthetic Movie: the drive could not read the whole disc. Clean the disc and put it in again, and I try \
         again. If that does not help, try the other drive. Details: {message}"
    );
    assert_eq!(sent, [(told, words)]);
    let log = job_log_of(h, &id);
    assert!(log.contains(&unread_line(reason)), "{log}");
    id
}

/// T36-R15, spec 6.3, PU5-R11: a copy that fails on read errors is counted, and the disc comes out with a message. The
/// disc inserted again copies again; the second read failure deletes the partial copy and takes the fallback with
/// sentence 7 while the disc is in, and the job goes on as a Direct job.
#[test]
fn a_copy_that_fails_on_read_errors_ejects_and_a_second_time_falls_back() {
    let h = fallback_harness("movie-direct-copy-read-errors", 1);
    let id = copy_unread(&h, COPY_FAILED);
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    wait_ripped_directly(&h, &id);
    let lines = h.transitions(&id);
    let fell = lines.iter().find(|line| line.new == State::Planned { mode: Mode::Direct }).unwrap();
    let read_error = Failure { class: FailureClass::MediaReadError, output: None };
    assert_eq!(fell.event, Some(Event::CopyFailed { failure: read_error, second: true }));
    assert!(!fell.actions.contains(&Action::Eject), "{fell:?}");
    assert_fell_back(&h, &id);
    assert_eq!(h.record(&id).copy_read_failures, 2);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 2, "two backup runs");
    assert!(!h.staging().join(&id).join("backup").exists(), "the partial copy is deleted");
    let log = job_log_of(&h, &id);
    assert_eq!(log.matches(&unread_line(COPY_FAILED)).count(), 2, "{log}");
    assert!(log.contains("the copy failed a second time on a read error: direct mode for 1 titles"), "{log}");
    assert!(h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv").is_file());
    assert_eq!(h.ejector().calls(), ["tok0", "tok0"], "after the first copy and after the rip");
}

/// PU5-R5, T36-R15: the engine stops right after the write of the copy's first read failure, before the eject. The disc
/// is still in at the restart, so the copy runs again at once. Its failure is the second one, and the job falls back
/// to direct mode with the disc in: there is one eject, after the rip.
#[test]
fn a_restart_before_the_eject_of_a_failed_copy_keeps_its_count() {
    let h = fallback_harness("movie-direct-copy-read-errors", 1);
    h.insert("tok0", "movie-direct");
    h.run_until_event("the first CopyFailed", |event| matches!(event, Event::CopyFailed { second: false, .. }));
    let id = movie_id(&h);
    let record = h.record(&id);
    assert_eq!((record.state, record.copy_read_failures), (State::Copying, 1));
    assert!(h.ejector().calls().is_empty(), "{:?}", h.ejector().calls());
    h.restart();
    wait_ripped_directly(&h, &id);
    assert_fell_back(&h, &id);
    assert_eq!(h.record(&id).copy_read_failures, 2);
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let lines = h.transitions(&id);
    let at = |event: Event| lines.iter().position(|line| line.event.as_ref() == Some(&event)).unwrap();
    assert!(at(Event::TitleRipped) < at(Event::Ejected), "{lines:?}");
}

/// PU5-R12: a job whose copy could not be read waits for its disc as one with an unread title does, so a `retry` with
/// the disc out is refused with sentence 6 and changes nothing.
#[test]
fn a_retry_of_a_failed_copy_with_the_disc_out_is_refused() {
    let h = copy_harness(Some("movie-direct-copy-read-errors"));
    let id = copy_unread(&h, COPY_FAILED);
    let (before, lines) = (h.record(&id), h.transitions(&id).len());
    let mut c = Client::open(&h);
    c.snapshot();
    let refusal = format!("job {id} waits for its disc; put it in again and it goes on by itself");
    assert_eq!(c.err("retry", json!({"job": id})), refusal);
    h.settle();
    assert_eq!(h.record(&id), before);
    assert_eq!(h.transitions(&id).len(), lines);
}

/// PU5-R8: the job may wait for weeks, so nothing of a copy that failed on read errors stays on staging. The stand-in's
/// failed copy leaves a file, so there was a folder to delete.
#[test]
fn nothing_of_a_failed_copy_is_left_on_staging() {
    let h = copy_harness(Some("movie-direct-copy-read-errors"));
    let id = copy_unread(&h, COPY_FAILED);
    let copy = h.staging().join(&id).join("backup");
    assert!(!copy.exists(), "{:?}", files_under(&copy));
    let log = job_log_of(&h, &id);
    assert_eq!(log.matches(&format!("the copy in {} failed and is deleted", copy.display())).count(), 1, "{log}");
}

/// PU5-R11: the drive does not open after the failed copy. The message says to take the disc out by hand,
/// `eject_failed` is sent as well, and the drive's own reason is in job.log alone.
#[test]
fn a_failed_copy_whose_disc_stays_in_says_to_take_it_out_by_hand() {
    let h = copy_harness(Some("movie-direct-copy-read-errors"));
    h.ejector().fail_next("stuck");
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Copying) });
    let message = "the disc could not be copied; the disc could not be ejected; take it out by hand, clean it and put \
                   it in again";
    assert_eq!(record.message.as_deref(), Some(message));
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|n| n.event).collect();
    assert_eq!(sent, [NotifyEvent::Failed { class: FailureClass::MediaReadError }, NotifyEvent::EjectFailed]);
    let log = job_log_of(&h, &id);
    assert!(log.contains("the eject failed: stuck"), "{log}");
}

/// PU5-R4: a job that fell back from a copy gets one pass, since the copy has read the disc twice: the film's one title
/// is tried once, and the disc comes out a second time with the title's message.
#[test]
fn a_film_fallen_back_from_a_copy_gets_one_pass() {
    let mut settings = copy_only();
    settings["direct_candidates_max"] = json!(1);
    // The rip's scenario gives its output file; the copy's, laid on last, gives the answers until they are changed.
    let variants =
        ["movie-direct-copy-plan", "movie-direct-copy", "movie-direct-read-errors", "movie-direct-copy-read-errors"];
    let h = harness(&variants, settings);
    let id = copy_unread(&h, COPY_FAILED);
    let rip = |answers: &Value| {
        let needles = json!(["mkv", "disc:0", KEY]);
        let responses = answers["responses"].as_array().unwrap();
        responses.iter().position(|response| response["args_contain"] == needles).unwrap()
    };
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    let failing = json_of(&scenarios.join("movie-direct-read-errors/makemkvcon64.json"));
    let path = h.tools().join("makemkvcon64.json");
    let mut answers = json_of(&path);
    let at = rip(&answers);
    answers["responses"][at] = failing["responses"][rip(&failing)].clone();
    fs::write(&path, answers.to_string()).unwrap();
    h.remove("tok0");
    h.insert("tok0", "movie-direct");
    let failed = |h: &Harness| h.transitions(&id).iter().filter(|line| line.new.as_str() == "Failed").count();
    h.wait("the second failure", |h| failed(h) == 2);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) });
    let message = "title 0 (119 min) could not be read; the disc was ejected; clean it and put it in again";
    assert_eq!(record.message.as_deref(), Some(message));
    assert_fell_back(&h, &id);
    assert_eq!((record.copy_read_failures, record.titles[0].read_failures, record.unread), (2, 1, true));
    let rips = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "mkv"));
    assert_eq!(rips.count(), 1);
    assert_eq!(h.ejector().calls(), ["tok0", "tok0"]);
}

/// Review focus 4: the staging share stops answering in the middle of the copy. The copy is ended with sentence 3 and
/// the job waits in AwaitingShare; once the share answers, the copy cut short is emptied, the disc is copied again
/// from the start, and the job goes on to its hold.
#[test]
fn a_share_lost_during_the_copy_waits_and_copies_again() {
    let h = copy_harness(Some("movie-direct-copy-hang"));
    h.set_limits(Limits {
        scan: Duration::from_secs(600),
        exit_wait: Duration::from_secs(600),
        stall: Duration::from_millis(100),
        no_line: Duration::from_secs(600),
        ..patient_limits()
    });
    h.restart();
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_taken(&h, "2");
    let copy = h.staging().join(&id).join("backup");
    fs::write(copy.join("left-by-the-cut-copy.bin"), b"partial").unwrap();
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy/makemkvcon64.json");
    fs::copy(base, h.tools().join("makemkvcon64.json")).unwrap();
    let staging = root(h.staging());
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Copying) });
    let lost = "makemkvcon made no progress for stall_timeout_s and the staging share does not answer; the copy was \
                ended";
    assert_eq!(record.message.as_deref(), Some(lost));
    assert_eq!(record.copy_read_failures, 0);
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_copied(&h, &id);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 2, "two backup runs");
    assert!(!copy.join("left-by-the-cut-copy.bin").exists());
    assert!(copy.join("BDMV").join("index.bdmv").is_file());
    let log = job_log_of(&h, &id);
    assert!(log.contains(&format!("the copy in {} was not complete and is deleted", copy.display())), "{log}");
}

/// T35-R31, T35-R32: the same with a `makemkvcon` that Windows cannot end. The job waits for the share, then for the
/// end of that `makemkvcon`, which holds a file in the copy's folder, and then copies the disc again.
#[test]
fn a_copy_that_windows_cannot_end_waits_and_copies_again() {
    let h = copy_harness(Some("movie-direct-copy-hang"));
    h.set_limits(Limits {
        scan: Duration::from_secs(600),
        exit_wait: Duration::from_secs(600),
        stall: Duration::from_millis(100),
        kill_wait: Duration::from_millis(100),
        no_line: Duration::from_secs(600),
        ..patient_limits()
    });
    h.restart();
    let stuck = h.cannot_end(&["backup"]);
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_taken(&h, "2");
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy/makemkvcon64.json");
    fs::copy(base, h.tools().join("makemkvcon64.json")).unwrap();
    let staging = root(h.staging());
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".to_string()));
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    assert!(stuck.killed());
    assert_eq!(h.record(&id).message, Some(format!("{COPY_SHARE_LOST}; {MAKEMKV_STAYS}")));

    h.host().set_running(vec!["makemkvcon64.exe".to_string()]);
    let copy = h.staging().join(&id).join("backup");
    fs::remove_dir_all(&copy).unwrap();
    // A folder that cannot be emptied.
    fs::write(&copy, b"held by the first copy").unwrap();
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    h.wait("AwaitingTool", |h| h.state_of(&id) == "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Copying) });
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1);

    stuck.free();
    h.host().set_running(Vec::new());
    fs::remove_file(&copy).unwrap();
    h.timers().fire_lasting(2 * SHARE_CHECK_MINUTES);
    wait_copied(&h, &id);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 2, "two backup runs");
    assert!(copy.join("BDMV").join("index.bdmv").is_file());
}

/// Design part 9.2, T36-R15, PU5-R9: a copy that prints no line for `exit_wait_min` is killed and, with the staging
/// share healthy, is a read failure like any other: the first one is counted and the disc comes out. The driver's
/// sentence is in job.log.
#[test]
fn a_silent_copy_is_killed_and_fails_as_a_read_error() {
    let h = copy_harness(Some("movie-direct-copy-hang"));
    h.set_limits(Limits {
        exit_wait: Duration::from_secs(2) * ci_factor(),
        stall: Duration::from_millis(100),
        ..patient_limits()
    });
    h.restart();
    copy_unread(&h, RIP_SILENT);
}

/// T36-R22: a cancelled copy fails as Unknown from Copying with the disc left in; a retry empties the copy cut short
/// and copies the disc again.
#[test]
fn a_cancelled_copy_fails_with_the_disc_left_in_and_copies_again_on_retry() {
    let h = copy_harness(Some("movie-direct-copy-hang"));
    hold_without_watchdogs(&h);
    let mut c = common::Client::open(&h);
    c.snapshot();
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    wait_taken(&h, "2");
    let copy = h.staging().join(&id).join("backup");
    fs::write(copy.join("left-by-the-cut-copy.bin"), b"partial").unwrap();
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy/makemkvcon64.json");
    fs::copy(base, h.tools().join("makemkvcon64.json")).unwrap();
    c.ok("cancel", json!({"job": id}));
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Copying) });
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    let last = h.transitions(&id).pop().unwrap();
    assert_eq!(last.event, Some(Event::CopyFailed { failure: unknown, second: false }));
    assert_eq!(record.copy_read_failures, 0);
    assert!(h.ejector().calls().is_empty(), "the disc is left in");
    c.ok("retry", json!({"job": id}));
    wait_copied(&h, &id);
    let retried = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::Retry));
    assert_eq!(retried.unwrap().actions, [Action::EmptyCopyDirectory, Action::CopyDisc]);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 2, "two backup runs");
    assert!(!copy.join("left-by-the-cut-copy.bin").exists());
    assert!(copy.join("BDMV").join("index.bdmv").is_file());
}

/// T36-R25 in the form the trial gave (no DVD was tried): a DVD in copy mode is not copied. It takes the fallback at
/// once with sentence 8, runs no backup and no scan of a copy, and goes on to rip its first title from the disc.
#[test]
fn a_dvd_in_copy_mode_is_not_copied_and_rips_its_most_likely_titles_directly() {
    let h = fallback_harness("movie-direct-copy-dvd", 1);
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    h.wait("Ripping", |h| h.transitions(&id).iter().any(|line| line.new == State::Ripping));
    h.settle();
    let lines = h.transitions(&id);
    let fell = lines.iter().find(|line| line.new == State::Planned { mode: Mode::Direct }).unwrap();
    assert_eq!(fell.event, Some(Event::CopyDone { scan_listed_titles: false, hash_errors: false }));
    let record = h.record(&id);
    let keys: Vec<&str> = record.plan.as_ref().unwrap().titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!(keys, ["t00-title01"]);
    assert!(record.notes.iter().any(|noted| noted.note == Note::DirectModeFallback), "{:?}", record.notes);
    let log = job_log_of(&h, &id);
    assert!(log.contains("a DVD is not copied whole: direct mode for 1 titles"), "{log}");
    assert_eq!((runs(&h, "makemkvcon64", "2"), runs(&h, "makemkvcon64", "3")), (0, 0), "no copy and no copy scan");
    assert!(!h.staging().join(&id).join("backup").exists());
}

/// T36-R25 with nothing to fall back to (`direct_candidates_max` 0): a DVD in copy mode fails as Unknown from Copying
/// with sentence 22 (T36-E17), copies nothing, makes no copy folder and leaves the disc in.
#[test]
fn a_dvd_in_copy_mode_with_nothing_to_rip_directly_fails_with_the_disc_left_in() {
    let h = copy_harness(Some("movie-direct-copy-dvd"));
    h.insert("tok0", "movie-direct");
    let id = movie_id(&h);
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Copying) });
    let dvd = "a DVD is not copied whole, and the plan has no title to rip directly: the disc is left in";
    assert_eq!(record.message.as_deref(), Some(dvd));
    assert_eq!(runs(&h, "makemkvcon64", "2"), 0, "no copy");
    assert!(!h.staging().join(&id).join("backup").exists(), "no copy folder");
    assert!(h.ejector().calls().is_empty(), "the disc is left in");
}

/// T36-R13: a copy that ended with hash errors (`MSG:5079`) is complete and kept, and each offered title's
/// `rip_reviews` holds `copy_hash_errors`.
#[test]
fn a_copy_with_hash_errors_is_kept_and_says_so() {
    let h = copy_harness(Some("movie-direct-copy-hash"));
    let id = copied(&h);
    let done = h.transitions(&id).into_iter().find(|line| matches!(line.event, Some(Event::CopyDone { .. })));
    assert_eq!(done.unwrap().event, Some(Event::CopyDone { scan_listed_titles: true, hash_errors: true }));
    let record = h.record(&id);
    assert_eq!(record.titles.len(), 2);
    for title in &record.titles {
        assert!(title.rip_reviews.contains(&ReviewReason::CopyHashErrors), "{}: {:?}", title.key, title.rip_reviews);
    }
    assert!(h.staging().join(&id).join("backup").join("BDMV").join("index.bdmv").is_file());
}

#[test]
fn a_first_verify_failure_moves_the_attempt_aside_and_rips_again() {
    let h = harness(&["movie-direct-rerip"], json!({}));
    let id = run_to(&h, "Ejected");
    let title = h.job_dir(&id).join(KEY);
    assert!(title.join("attempt-1/rip.txt").is_file());
    assert!(title.join("attempt-1/header.json").is_file());
    assert!(title.join("rip.txt").is_file() && !title.join("attempt-2").exists());
    let record = h.record(&id);
    assert_eq!((record.titles[0].attempts, record.titles[0].verified), (2, true));
    assert!(record.titles[0].rip_reviews.is_empty());
    assert_eq!(record.titles[0].verify_failures, 1);
    assert!(events(&h, &id).contains(&Event::TitleVerifyFailed { second: false, last: true }));
}

#[test]
fn a_second_verify_failure_goes_on_and_records_verify_failed() {
    let h = harness(&["movie-direct-verify-twice"], json!({}));
    let id = run_to(&h, "Ejected");
    let title = h.record(&id).titles[0].clone();
    assert_eq!(title.rip_reviews, vec![ReviewReason::VerifyFailed]);
    assert_eq!((title.attempts, title.verify_failures), (2, 2));
    let found: Vec<Event> = events(&h, &id).into_iter().filter(|e| matches!(e, Event::TitleVerifyFailed { .. })).collect();
    assert_eq!(found, vec![Event::TitleVerifyFailed { second: false, last: true }, Event::TitleVerifyFailed { second: true, last: true }]);
}

/// The stand-ins' header `name` of `movie-direct`, made to list 11 chapters in place of 12.
fn one_chapter_fewer(h: &Harness, name: &str) {
    let mut header = ident_of(&h.tools().join(name));
    let chapters = &mut header["chapters"][0]["num_entries"];
    assert_eq!(*chapters, json!(12), "{name}");
    *chapters = json!(11);
    write_header(h, name, &header);
}

/// FM-R5: a rip whose header lists one chapter fewer than the scan's 12, as ffprobe does after a repeated mark, is not
/// ripped again. job.log says so once, though later steps make the rip's report again. The finished file holds as many
/// as the rip.
#[test]
fn a_repeated_chapter_mark_is_ripped_once() {
    let h = harness(&[], json!({}));
    one_chapter_fewer(&h, RAW_HEADER);
    one_chapter_fewer(&h, PARTIAL_HEADER);
    let id = run_to(&h, "Filed");
    h.settle();
    let title = &h.record(&id).titles[0];
    assert_eq!((title.attempts, title.verify_failures, title.verified), (1, 0, true));
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "one rip");
    let log = job_log_of(&h, &id);
    let sentence =
        "chapters: the scan counts 12, the file lists 11; a mark at or before the time of an earlier one is left out";
    assert_eq!(log.matches(&format!("{KEY}: {sentence}")).count(), 1, "{log}");
    assert_eq!(log.matches(sentence).count(), 1, "{log}");
}

/// A freshly installed MakeMKV leaves empty forced-only subtitle tracks out of the file and says nothing of it. The
/// title is verified at the first rip and filed, and later steps count the stream as removed too: with one English
/// subtitle stream left there is nothing to read of the subtitles. job.log says once what the file lacks.
#[test]
fn forced_only_tracks_dropped_without_a_message_are_ripped_once_and_filed() {
    let h = harness(&["movie-direct-one-sub"], json!({}));
    more_subtitles(&h, 3, &[("eng", "6144")]);
    // The finished file holds the English subtitle, which the rip's header gives as its track 2.
    let mut subtitle = ident_of(&h.tools().join(RAW_HEADER))["tracks"][2].clone();
    subtitle["properties"]["track_name"] = json!("English");
    let mut finished = ident_of(&h.tools().join(PARTIAL_HEADER));
    finished["tracks"].as_array_mut().unwrap().push(subtitle);
    write_header(&h, PARTIAL_HEADER, &finished);
    let rip = fs::read_to_string(h.tools().join("rip.txt")).unwrap();
    assert!(!rip.contains("MSG:4047") && !rip.contains("MSG:4007"), "{rip}");
    let id = run_to(&h, "Filed");
    h.settle();
    let record = h.record(&id);
    let title = &record.titles[0];
    assert_eq!((title.attempts, title.verify_failures, title.verified), (1, 0, true));
    assert!(title.rip_reviews.is_empty(), "{:?}", title.rip_reviews);
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "one rip");
    assert!(!h.job_dir(&id).join(KEY).join("subs").exists(), "one subtitle stream is not read");
    let log = job_log_of(&h, &id);
    let sentence = "subtitles: the file lacks the forced-only stream 3, and no message says so; it counts as empty";
    assert_eq!(log.matches(&format!("{KEY}: {sentence}")).count(), 1, "{log}");
    assert_eq!(log.matches(sentence).count(), 1, "{log}");
}

/// Two English subtitle streams, each with its forced-only stream, and a file of three subtitle tracks that carry no
/// source: either forced-only stream may be the one that stayed. The title is held for the owner, never guessed.
#[test]
fn forced_only_tracks_that_nothing_tells_apart_are_held_for_review() {
    let h = harness(&["movie-direct-one-sub"], json!({}));
    more_subtitles(&h, 3, &[("eng", "6144"), ("eng", "0"), ("eng", "6144")]);
    let mut header = ident_of(&h.tools().join(RAW_HEADER));
    let tracks = header["tracks"].as_array_mut().unwrap();
    for id in [3, 4] {
        let mut track = tracks[2].clone();
        track["id"] = json!(id);
        tracks.push(track);
    }
    write_header(&h, RAW_HEADER, &header);
    let id = run_to(&h, "Ejected");
    let title = h.record(&id).titles[0].clone();
    assert_eq!(title.rip_reviews, vec![ReviewReason::VerifyFailed]);
    assert_eq!((title.attempts, title.verify_failures), (2, 2));
    let log = job_log_of(&h, &id);
    let sentence = "subtitles: the file lacks 1 of the 2 forced-only tracks, and nothing shows which";
    assert!(log.contains(sentence), "{log}");
}

/// T8-a: every compared rip gets its notes in job.log, also one that fails for another reason. Both rips here lack the
/// sound track and list one chapter fewer than the scan.
#[test]
fn a_failed_rip_gets_its_chapter_note_too() {
    let h = harness(&["movie-direct-verify-twice"], json!({}));
    one_chapter_fewer(&h, RAW_HEADER);
    let id = run_to(&h, "Ejected");
    assert_eq!(h.record(&id).titles[0].verify_failures, 2);
    let log = job_log_of(&h, &id);
    let note = format!(
        "{KEY}: chapters: the scan counts 12, the file lists 11; a mark at or before the time of an earlier one is \
         left out"
    );
    assert_eq!(log.matches(&note).count(), 2, "{log}");
}

/// Review round 1, V9 (design part 5.3, spec 6.2 step 7): a header read that fails in Ripping is the rip's failure,
/// classed Unknown with its sentence, never a verification failure: no silent re-rip and no eject.
#[test]
fn a_header_read_that_fails_in_ripping_fails_the_rip_as_unknown_without_a_rerip() {
    let h = harness(&["movie-direct-ident-error"], json!({}));
    let id = run_to(&h, "Failed");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    assert_eq!(record.message.as_deref(), Some("ffprobe exited with code 1"));
    let found = events(&h, &id);
    let unknown = Failure { class: FailureClass::Unknown, output: None };
    assert!(found.contains(&Event::TitleRipFailed { failure: unknown }), "{found:?}");
    assert!(!found.iter().any(|e| matches!(e, Event::TitleVerifyFailed { .. })), "{found:?}");
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "one rip");
    assert!(!h.job_dir(&id).join(KEY).join("attempt-1").exists());
    let title = &record.titles[0];
    assert!(!title.verified && title.rip_reviews.is_empty() && title.verify_failures == 0, "{title:?}");
    assert!(h.ejector().calls().is_empty());
    let last = h.notifications().into_iter().last().unwrap();
    assert_eq!(last.event, NotifyEvent::Failed { class: FailureClass::Unknown });
    assert!(last.message.contains("ffprobe exited with code 1"), "{}", last.message);
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(!log.contains("verification failed"), "{log}");
}

/// Review round 1, V9: a header read past its time limit is the rip's failure too. The header limit is 10 s, so this
/// test takes more than 10 s.
#[test]
fn a_header_read_past_its_limit_in_ripping_fails_the_rip_as_unknown() {
    let h = harness(&[], json!({}));
    end_hangs_after_10_s(&h);
    header_answer(&h, "title_t00.mkv", |header| header["hang_after_line"] = json!(0));
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    let (started, cap) = (Instant::now(), Duration::from_secs(40) * ci_factor());
    let ended = |h: &Harness| h.transitions(&id).iter().any(|line| matches!(line.new.as_str(), "Failed" | "Ejected"));
    while !ended(&h) {
        assert!(started.elapsed() < cap, "no Failed or Ejected within {cap:?}: {:?}", h.transitions(&id));
        std::thread::sleep(Duration::from_millis(20));
    }
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with("ffprobe did not finish within 10 s and was killed"), "{message}");
    assert!(!events(&h, &id).iter().any(|e| matches!(e, Event::TitleVerifyFailed { .. })));
    assert_eq!(runs(&h, "makemkvcon64", "2"), 1, "one rip");
    assert!(h.ejector().calls().is_empty());
}

#[test]
fn index_drift_rescans_as_rescan_2_and_rips_the_mapped_index() {
    let h = harness(&["movie-direct-drift"], json!({}));
    let id = run_to(&h, "Ejected");
    let dir = h.job_dir(&id);
    assert!(dir.join("rescan-2.txt").is_file() && !dir.join("rescan-3.txt").exists());
    let summary = json_of(&dir.join(KEY).join("rip-summary.json"));
    assert_eq!((&summary["title"], &summary["rip_index"]), (&json!(0), &json!(1)));
    assert_eq!(h.record(&id).titles[0].rip_index, Some(1));
    // The title moved under its first run, so that one began and nothing was measured of it.
    let begun = "rip t00-00800 4096: t00-00800/rip.txt";
    assert_eq!(common::news_of(&h, &id)[..3], [begun, begun, "rip t00-00800 4096: measured"]);
}

/// The text of `<name>` in the title folder `dir`, with `\n` line ends.
fn output_of(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap_or_else(|error| panic!("{name}: {error}")).replace("\r\n", "\n")
}

/// F14 of phase 4's acceptance: the run the index guard stopped keeps its output and its run files under its own name,
/// and `rip.txt` is the run that made the title.
#[test]
fn a_run_stopped_by_the_index_guard_keeps_its_output_beside_the_rips() {
    let h = harness(&["movie-direct-drift"], json!({"keep_tuning_evidence": true}));
    let log = h.tools().join("MakeMKV_log.txt");
    fs::write(&log, b"debug line\n").unwrap();
    // As in the debug log's own test: FakeHost's clock is fixed, so the log is dated after every call (S61).
    let after_start = std::time::UNIX_EPOCH + Duration::from_secs(h.host().now_unix() + 60);
    fs::File::options().write(true).open(&log).unwrap().set_modified(after_start).unwrap();
    h.host().set_debug_log(&log);
    let id = run_to(&h, "Ejected");
    let title = h.job_dir(&id).join(KEY);
    let stopped = output_of(&title, "rip-stopped-1.txt");
    assert!(stopped.contains("added as title #1") && !stopped.contains("1 titles saved"), "{stopped}");
    assert!(output_of(&title, "rip.txt").contains("Copy complete. 1 titles saved."));
    for run in ["rip-stopped-1.txt", "rip.txt"] {
        for suffix in [".stderr", ".timing.jsonl", ".exit.json", ".makemkv-debug.txt"] {
            assert!(title.join(format!("{run}{suffix}")).is_file(), "{run}{suffix}");
        }
    }
    assert!(!title.join("rip-stopped-2.txt").exists());
    let job_log = job_log_of(&h, &id);
    assert!(job_log.contains(&format!("{KEY}: the stopped run's output was kept as rip-stopped-1.txt")), "{job_log}");
}

/// T45-E12: the scan and the rip add a playlist before the planned file and then skip it (`MSG:3309`), so the planned
/// file's `3307` number is one more than its index. The index guard passes: no rescan.
#[test]
fn a_title_added_and_then_skipped_before_the_planned_file_rips_without_a_rescan() {
    let h = harness(&["movie-direct-added-then-skipped"], json!({}));
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("Ejected or Failed", |h| {
        h.transitions(&id).iter().any(|line| matches!(line.new.as_str(), "Ejected" | "Failed"))
    });
    let record = h.record(&id);
    assert!(h.transitions(&id).iter().any(|line| line.new.as_str() == "Ejected"), "{:?}", record.message);
    assert!(!h.job_dir(&id).join("rescan-2.txt").exists());
    let title = &record.titles[0];
    assert_eq!((title.scan_title, title.rip_index), (0, Some(0)));
}

#[test]
fn a_third_mismatch_fails_the_title_as_unknown() {
    let h = harness(&["movie-direct-drift-thrice"], json!({}));
    let id = run_to(&h, "Failed");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    assert_eq!(record.message.as_deref(), Some("the index guard found t00-00800 moved three times"));
    let dir = h.job_dir(&id);
    assert!(dir.join("rescan-2.txt").is_file() && dir.join("rescan-3.txt").is_file() && !dir.join("rescan-4.txt").exists());
}

/// A harness whose rip's first, second and later runs begin with the line `run 1`, `run 2` and `run 3`, each stopped by
/// the index guard.
fn stopped_thrice() -> Harness {
    let h = harness(&["movie-direct-drift-thrice"], json!({}));
    let path = h.tools().join("makemkvcon64.json");
    let mut scenario = json_of(&path);
    let responses = scenario["responses"].as_array_mut().unwrap();
    let at = responses.iter().position(|response| response["stdout"] == "rip.txt").unwrap();
    let rip = responses.remove(at);
    let text = fs::read_to_string(h.tools().join("rip.txt")).unwrap();
    for n in 1..=3 {
        fs::write(h.tools().join(format!("rip-run-{n}.txt")), format!("MSG:1,0,0,\"run {n}\"\n{text}")).unwrap();
        let mut response = rip.clone();
        response["stdout"] = json!(format!("rip-run-{n}.txt"));
        responses.push(response);
    }
    fs::write(&path, scenario.to_string()).unwrap();
    h
}

/// Asserts that `<name>` in the title folder `dir` is the output of `stopped_thrice`'s run `n`.
fn assert_run(dir: &Path, name: &str, n: usize) {
    let output = output_of(dir, name);
    assert!(output.starts_with(&format!("MSG:1,0,0,\"run {n}\"\n")), "{name}: {output}");
    assert!(dir.join(format!("{name}.exit.json")).is_file(), "{name}.exit.json");
}

/// F14: of three stopped runs the first two keep their output under their own names, and the third's is `rip.txt`, so
/// the title's log is still the last run's.
#[test]
fn each_of_three_runs_stopped_by_the_index_guard_keeps_its_own_output() {
    let h = stopped_thrice();
    let id = run_to(&h, "Failed");
    assert_eq!(h.record(&id).message.as_deref(), Some("the index guard found t00-00800 moved three times"));
    let title = h.job_dir(&id).join(KEY);
    for (name, n) in [("rip-stopped-1.txt", 1), ("rip-stopped-2.txt", 2), ("rip.txt", 3)] {
        assert_run(&title, name, n);
    }
    assert!(!title.join("rip-stopped-3.txt").exists());
}

/// F14: a stopped run's output whose next run never began, so that there is no `rip.txt`, belongs to the earlier
/// attempt: a retry moves it aside, and the new attempt counts its own stopped runs from 1.
#[test]
fn a_retry_moves_a_stopped_runs_output_aside_when_no_later_run_began() {
    let h = stopped_thrice();
    let id = run_to(&h, "Failed");
    h.settle();
    let title = h.job_dir(&id).join(KEY);
    for file in ["rip.txt", "rip.txt.stderr", "rip.txt.timing.jsonl", "rip.txt.exit.json"] {
        fs::remove_file(title.join(file)).unwrap();
    }
    let mut c = common::Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    let failed = |h: &Harness| h.transitions(&id).iter().filter(|line| line.new.as_str() == "Failed").count();
    h.wait("the retry's failure", |h| failed(h) == 2);
    assert_run(&title.join("attempt-1"), "rip-stopped-1.txt", 1);
    assert_run(&title.join("attempt-1"), "rip-stopped-2.txt", 2);
    assert_run(&title, "rip-stopped-1.txt", 3);
    assert!(title.join("rip-stopped-2.txt").is_file() && !title.join("rip-stopped-3.txt").exists());
}

/// Design part 9.5, T35-R26: with no filed rip to delete, the job waits, and its message and the `waiting`
/// notification say how much room the staging root is missing (sentence 15).
#[test]
fn short_staging_space_waits_in_awaiting_space() {
    let h = harness(&[], json!({}));
    h.shares().set_free(&root(h.staging()), 100);
    let id = run_to(&h, "AwaitingSpace");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingSpace { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{} needs ", root(h.staging()))), "{message}");
    assert!(message.ends_with(" GB needed, 0.0 GB free)"), "{message}");
    let waiting = h.notifications().into_iter().find(|n| n.event == NotifyEvent::Waiting { reason: WaitReason::Space });
    let told = "Synthetic Movie: there is not enough free space. Free some, and I go on by myself.";
    assert_eq!(waiting.expect("a waiting notification").message, format!("{told} Details: {message}"));
}

/// PU-3: a wait of the disc phase that ends while the job's disc is out asks for the disc again.
#[test]
fn a_wait_that_ends_without_the_disc_asks_for_it_again() {
    let h = harness(&[], json!({}));
    let staging = root(h.staging());
    h.shares().set_reach(&staging, Reach::Unreachable("gone".into()));
    run_to(&h, "AwaitingShare");
    h.settle();
    h.remove("tok0");
    h.wait("removal seen", |h| h.drives_json()["drives"]["tok0"]["fingerprint"] == json!(null));
    h.settle();
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    h.wait("resumed", |h| h.notifications().iter().any(|n| n.event == NotifyEvent::Resumed));
    let resumed = h.notifications().into_iter().find(|n| n.event == NotifyEvent::Resumed).unwrap();
    assert_eq!(resumed.message, "Synthetic Movie: I can go on. Put the disc in again.");
}

#[test]
fn an_unreachable_root_at_check_space_feeds_share_lost() {
    let h = harness(&[], json!({}));
    h.shares().set_reach(&root(h.staging()), Reach::Unreachable("gone".into()));
    let id = run_to(&h, "AwaitingShare");
    assert_eq!(h.record(&id).state, State::AwaitingShare { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    assert!(events(&h, &id).contains(&Event::ShareLost));
    h.settle();
    assert_eq!(h.record(&id).message, Some(format!("{} is unreachable: gone", root(h.staging()))));
}

/// Review round 1, V15 (design part 6.1, "the error says which"): CheckSpace's ShareLost names the root that does not
/// answer and why, in the record, the waiting notification and job.log.
#[test]
fn an_unreachable_library_at_check_space_names_it_in_the_waiting_message() {
    let h = harness(&[], json!({}));
    let movies = root(h.library());
    h.shares().set_reach(&movies, Reach::Unreachable("cable out".into()));
    let id = run_to(&h, "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    let why = format!("{movies} is unreachable: cable out");
    assert_eq!(record.message.as_deref(), Some(why.as_str()));
    let waiting = h.notifications().into_iter().find(|n| n.event == NotifyEvent::Waiting { reason: WaitReason::Share });
    let told =
        "Synthetic Movie: I cannot reach the network share or write to it. Check that the storage is on. I try again \
         by myself.";
    assert_eq!(waiting.expect("a waiting notification").message, format!("{told} Details: {why}"));
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains(&format!("check space: {why}")), "{log}");
}

/// Review round 1 of pull request 3 (R33, R11): CheckSpace reaches a staging share that does not answer once, never
/// reaches the library after it, and writes no access line for a root it did not use.
#[test]
fn an_unreachable_staging_is_reached_once_and_logs_no_stale_access() {
    let h = harness(&[], json!({}));
    let (staging, library) = (root(h.staging()), root(h.library()));
    h.shares().set_reach(&staging, Reach::Unreachable("gone".into()));
    h.shares().set_access(&library, "the session's access");
    let id = run_to(&h, "AwaitingShare");
    h.settle();
    assert_eq!(h.shares().reaches(&staging), 1);
    assert_eq!(h.shares().reaches(&library), 0);
    assert_eq!(h.record(&id).message, Some(format!("{staging} is unreachable: gone")));
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(!log.contains("share access for"), "{log}");
}

/// Review round 1 of pull request 3 (R33): CheckSpace reaches each root once, staging included.
#[test]
fn a_reachable_staging_is_reached_once_at_check_space() {
    let h = harness(&[], json!({}));
    let (staging, library) = (root(h.staging()), root(h.library()));
    h.shares().set_free(&staging, 100);
    run_to(&h, "AwaitingSpace");
    h.settle();
    assert_eq!(h.shares().reaches(&staging), 1);
    assert_eq!(h.shares().reaches(&library), 1);
}

/// Review round 1, V5 (spec 7, 10.1, 10.2; RR1-8): a title staging folder that cannot be emptied or made is a write
/// error on staging, classed by the share check, so the job waits in AwaitingShare to return to Ripping instead of
/// failing; makemkvcon never runs.
#[test]
fn a_title_folder_that_cannot_be_made_waits_in_awaiting_share() {
    let h = harness(&[], json!({}));
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    // A regular file where the job's staging folder goes, so emptying `<staging>/<id>/rip/<key>` fails on every OS.
    fs::write(h.staging().join(&id), b"").unwrap();
    run_to(&h, "AwaitingShare");
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    let write_error = Failure { class: FailureClass::Output, output: Some(OutputCause::WriteError) };
    assert!(events(&h, &id).contains(&Event::TitleRipFailed { failure: write_error }));
    let rip_dir = h.staging().join(&id).join("rip").join(KEY);
    let message = record.message.unwrap_or_default();
    assert!(message.starts_with(&format!("{}: ", rip_dir.display())), "{message}");
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|n| n.event).collect();
    assert!(sent.contains(&NotifyEvent::Waiting { reason: WaitReason::Share }), "{sent:?}");
    assert!(!sent.iter().any(|e| matches!(e, NotifyEvent::Failed { .. })), "{sent:?}");
    assert!(!h.job_dir(&id).join(KEY).join("rip.txt").exists());
}

/// Writes `root` as `key` into data/settings.json and restarts, so the next job starts with it (design part 6.2).
fn with_root(h: &Harness, key: &str, root: &Path) {
    let path = h.data().join("settings.json");
    let mut stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    stored[key] = json!(root.to_str().unwrap());
    fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
    h.restart();
}

/// Design part 6.2, Ruling W15: CheckSpace itself creates a missing staging_root whose parent is a folder, before its
/// space check: with too little space the job stops in AwaitingSpace, before any rip could make a folder, and the root
/// is there and empty (review round 1 of pull request 3, R18).
#[test]
fn a_missing_staging_root_under_an_existing_parent_is_created_at_check_space() {
    let h = harness(&[], json!({}));
    let engine = h.staging().join("engine");
    with_root(&h, "staging_root", &engine);
    h.shares().set_free(&root(&engine), 100);
    let id = run_to(&h, "AwaitingSpace");
    h.settle();
    assert!(engine.is_dir(), "CheckSpace did not make the staging root");
    assert_eq!(fs::read_dir(&engine).unwrap().count(), 0);
    assert_eq!(h.record(&id).state, State::AwaitingSpace { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
}

/// Ruling W15: only the last folder is ever created; a staging root whose parent is missing is ShareLost naming both.
#[test]
fn a_missing_parent_is_not_created() {
    let h = harness(&[], json!({}));
    let parent = h.staging().join("absent");
    let engine = parent.join("engine");
    with_root(&h, "staging_root", &engine);
    let id = run_to(&h, "AwaitingShare");
    h.settle();
    let why = format!("{} does not exist and could not be created: {} is not a folder", engine.display(), parent.display());
    assert_eq!(h.record(&id).message.as_deref(), Some(why.as_str()));
    assert!(!parent.exists());
}

/// Design part 7.1: job.log names the share access CheckSpace used, for each root the connector reports one for, and
/// nothing with the default fake, so `whole_job`'s job.log is unchanged.
#[test]
fn the_share_access_line_is_written_when_the_connector_reports_one() {
    let h = harness(&[], json!({}));
    let (staging, library) = (root(h.staging()), root(h.library()));
    h.shares().set_access(&staging, "the session's access");
    h.shares().set_access(&library, "lazymkv's stored credential");
    let id = run_to(&h, "Ripping");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains(&format!("share access for {staging}: the session's access")), "{log}");
    assert!(log.contains(&format!("share access for {library}: lazymkv's stored credential")), "{log}");
    let plain = harness(&[], json!({}));
    let id = run_to(&plain, "Ripping");
    let log = fs::read_to_string(plain.job_dir(&id).join("job.log")).unwrap();
    assert!(!log.contains("share access for"), "{log}");
}

#[test]
fn no_java_records_label_rule_unavailable() {
    let h = harness(&[], json!({"tool_paths": {"java": null}}));
    let id = run_to(&h, "Ejected");
    let notes = h.record(&id).notes;
    let noted = notes.iter().find(|n| n.note == Note::LabelRuleUnavailable).expect("label_rule_unavailable");
    assert_eq!((noted.stream, noted.detail.as_str()),
        (None, "no Java runtime was found, so label rule 8.3.2 does not apply (spec 10.2)"));
    assert_eq!(events(&h, &id).iter().filter(|e| **e == Event::ToolMissing { tool: Tool::Java }).count(), 1);
}

#[test]
fn the_scan_records_its_version_and_java_use_in_job_log() {
    let h = harness(&["movie-direct-java"], json!({}));
    let id = run_to(&h, "Ejected");
    assert!(fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap().contains("scan: MakeMKV 2.0.0; java in use: true"));
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Ejected");
    assert!(fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap().contains("scan: MakeMKV 2.0.0; java in use: false"));
}

#[test]
fn removing_the_disc_mid_rip_kills_makemkvcon_and_feeds_only_media_removed() {
    let h = harness(&["movie-direct-hang"], json!({}));
    let id = run_to(&h, "Ripping");
    let rip = h.job_dir(&id).join(KEY).join("rip.txt");
    h.wait("the rip runs", |_| rip.is_file());
    h.remove("tok0");
    h.wait("MediaRemoved", |h| events(h, &id).contains(&Event::MediaRemoved));
    let exit = h.job_dir(&id).join(KEY).join("rip.txt.exit.json");
    h.wait("the killed rip's exit file", |_| exit.is_file());
    h.settle();
    assert_ne!(json_of(&exit)["exit_code"], json!(0));
    let found = events(&h, &id);
    assert!(!found.iter().any(|e| matches!(e, Event::TitleRipFailed { .. })), "{found:?}");
    let last = h.transitions(&id).pop().unwrap();
    assert_eq!((last.event, last.new), (Some(Event::MediaRemoved), State::Ripping));
}

#[test]
fn a_disc_name_in_windows_1252_reaches_ejected_with_scan_txt_unchanged() {
    let h = harness(&["movie-direct-cp1252"], json!({}));
    let id = run_to(&h, "Ejected");
    let scenario = fs::read(h.tools().join("scan.txt")).unwrap();
    assert!(String::from_utf8(scenario.clone()).is_err(), "the variant's scan.txt holds the raw byte 0xE9");
    assert_eq!(fs::read(h.job_dir(&id).join("scan.txt")).unwrap(), scenario);
    assert_eq!(h.record(&id).plan.unwrap().mode, Mode::Direct);
    // No engine output carries CINFO 2, so this pins the planner's reading of the recorded bytes, Step 4 item 5's calls.
    let read = lazymkv_core::disc::disc(&lazymkv_core::robot::parse(&String::from_utf8_lossy(&scenario))).unwrap();
    assert_eq!(read.name.as_deref(), Some("Synthetic Movie Caf\u{fffd}"));
}

#[test]
fn no_makemkvcon_waits_in_awaiting_tool() {
    let h = harness(&[], json!({"tool_paths": {"makemkvcon": null}}));
    let id = run_to(&h, "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    assert!(h.notifications().iter().any(|n| n.event == NotifyEvent::Waiting { reason: WaitReason::Tool }));
    assert!(!h.job_dir(&id).join("scan.txt").exists());
}

/// Review round 1, V8, and FM-11 (spec 10.2: "Without ffprobe no disc is started"): RunScan waits for ffprobe before it
/// lists the drives, so nothing is listed, profiled, scanned or ripped.
#[test]
fn no_ffprobe_starts_no_disc() {
    let h = harness(&[], json!({"tool_paths": {"ffprobe": null}}));
    let id = run_to(&h, "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    assert!(events(&h, &id).contains(&Event::ToolMissing { tool: Tool::Ffprobe }));
    assert!(h.notifications().iter().any(|n| n.event == NotifyEvent::Waiting { reason: WaitReason::Tool }));
    let dir = h.job_dir(&id);
    for file in ["drive-list.txt", "scan.txt", "job.mmcp.xml"] {
        assert!(!dir.join(file).exists(), "{file}");
    }
    assert!(!h.staging().join(&id).join("rip").exists());
}

/// Review round 1, V8, and FM-11: ffprobe lost after the scan stops the job before RipTitle runs makemkvcon, so no rip
/// is made that VerifyFile could not check and a return would delete.
#[test]
fn ffprobe_lost_before_the_rip_waits_without_ripping() {
    let h = harness(&[], json!({}));
    let stored = json_of(&h.data().join("settings.json"));
    let tool = std::path::PathBuf::from(stored["tool_paths"]["ffprobe"].as_str().unwrap());
    let aside = tool.with_extension("aside");
    // `--profile=` leaves out the drive listings: the hook runs at the scan, after RunScan found ffprobe.
    h.on_spawn(&["--profile=", "info"], move || {
        let _ = fs::rename(&tool, &aside);
    });
    let id = run_to(&h, "AwaitingTool");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingTool { return_to: Box::new(State::Ripping) });
    assert!(!h.job_dir(&id).join(KEY).join("rip.txt").exists());
    assert!(!h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv").exists());
}

#[test]
fn a_makemkvcon_below_the_minimum_version_waits_in_awaiting_tool() {
    let h = harness(&[], json!({"makemkv_min_version": "2.0.1"}));
    let id = run_to(&h, "AwaitingTool");
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    assert_eq!(record.message.as_deref(), Some("makemkvcon64 is version 2.0.0, below makemkv_min_version 2.0.1"));
    assert!(!h.job_dir(&id).join("scan.txt").exists());
}

#[test]
fn a_scan_licence_message_waits_in_awaiting_makemkv() {
    let h = harness(&["movie-direct-licence"], json!({}));
    let id = run_to(&h, "AwaitingMakeMkv");
    h.settle();
    assert_eq!(h.record(&id).state, State::AwaitingMakeMkv { return_to: Box::new(State::Fingerprinted) });
    let waiting = h.notifications().into_iter().last().unwrap();
    assert_eq!(waiting.event, NotifyEvent::Waiting { reason: WaitReason::Makemkv });
    assert!(waiting.message.contains("Evaluation period has expired"));
}

#[test]
fn a_licence_message_during_a_rip_waits_in_awaiting_makemkv() {
    let h = harness(&["movie-direct-rip-licence"], json!({}));
    let id = run_to(&h, "AwaitingMakeMkv");
    assert_eq!(h.record(&id).state, State::AwaitingMakeMkv { return_to: Box::new(State::Ripping) });
    assert!(events(&h, &id).contains(&Event::LicenceMessage));
}

#[test]
fn the_eject_fake_failure_sends_eject_failed_and_ends_the_disc_phase() {
    let h = harness(&[], json!({}));
    h.ejector().fail_next("stuck");
    let id = run_to(&h, "Ejected");
    // KeepAwake is released only once the file phase has filed the job, and step 10a's pass writes nothing `settle`
    // watches, so the wait is on the persisted stop.
    h.wait("the job is filed", |h| h.transitions(&id).iter().any(|line| line.new.as_str() == "Filed"));
    h.settle();
    assert!(events(&h, &id).contains(&Event::EjectFailed));
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|n| n.event).collect();
    assert!(sent.contains(&NotifyEvent::EjectFailed) && !sent.contains(&NotifyEvent::DiscDone));
    assert_eq!(h.awake().holders(), 0);
}

#[test]
fn the_removal_its_own_eject_causes_is_not_fed() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Ejected");
    h.wait("removal seen", |h| h.drives_json()["drives"]["tok0"]["fingerprint"] == json!(null));
    h.settle();
    assert!(!events(&h, &id).contains(&Event::MediaRemoved));
    assert_eq!(h.ejector().calls(), vec!["tok0".to_string()]);
}

#[test]
fn the_scan_does_not_wait_for_a_slow_lookup() {
    let h = harness(&[], json!({}));
    h.scan_waits_for_lookups(false);
    let gate = h.http().gate(&lazymkv_clients::dischash_url(&h.fingerprint("movie-direct")));
    let id = run_to(&h, "Ejected");
    assert!(h.record(&id).plan.unwrap().identity.lookup_pending);
    gate.open();
}

#[test]
fn a_remembered_decision_is_applied_and_copied_as_remembered_json() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    let text = format!(concat!(
        r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","tmdb":{{"kind":"movie","id":900001}},"titles":[{{"#,
        r#""source_file":"00800.mpls","dvd_title":null,"segment_map":"1","seconds":7150,"role":{{"role":"feature"}},"#,
        r#""audio":[],"subtitles":[]}}]}}"#), fp = fp);
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")), &text).unwrap();
    let id = run_to(&h, "Ejected");
    let plan = h.record(&id).plan.unwrap();
    assert_eq!((plan.identity.step, plan.identity.confidence), (IdentityStep::Remembered, 1.0));
    assert_eq!(fs::read(h.job_dir(&id).join("remembered.json")).unwrap(), text.as_bytes());
}

/// Review round 1 (the prerequisite of V14): a Plan whose data folder holds no remembered decision removes a job copy
/// an earlier Plan left, so the job folder never holds a remembered file its plan did not use.
#[test]
fn plan_removes_a_remembered_copy_the_data_folder_no_longer_holds() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    h.insert("tok0", "movie-direct");
    h.run_until("Scanned");
    let id = format!("{}-1", fp.to_ascii_lowercase());
    let copy = h.job_dir(&id).join("remembered.json");
    fs::write(&copy, format!(r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","titles":[]}}"#)).unwrap();
    h.restart();
    h.run_until("Planned");
    assert!(!copy.exists());
    assert_ne!(h.record(&id).plan.unwrap().identity.step, IdentityStep::Remembered);
}

/// The final review of review round 1 (C7): a Plan whose copy of the remembered decision cannot be written removes the
/// copy an earlier Plan of the job left, so Decide never reads overrides this plan did not use; the plan still applies
/// the data folder's decision, and job.log names the copy that was not written.
#[test]
fn a_remembered_copy_that_cannot_be_written_removes_the_earlier_copy() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")), format!(concat!(
        r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","tmdb":{{"kind":"movie","id":900001}},"titles":[{{"#,
        r#""source_file":"00800.mpls","dvd_title":null,"segment_map":"1","seconds":7150,"role":{{"role":"feature"}},"#,
        r#""audio":[],"subtitles":[]}}]}}"#), fp = fp)).unwrap();
    h.insert("tok0", "movie-direct");
    h.run_until("Scanned");
    let id = format!("{}-1", fp.to_ascii_lowercase());
    let copy = h.job_dir(&id).join("remembered.json");
    fs::write(&copy, format!(r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","titles":[]}}"#)).unwrap();
    // A folder where write_atomic puts its temporary file fails the write before it touches the copy, on every OS.
    fs::create_dir_all(h.job_dir(&id).join(format!("remembered.json{}", lazymkv_platform::TEMP_SUFFIX))).unwrap();
    h.restart();
    h.run_until("Planned");
    assert!(!copy.exists());
    assert_eq!(h.record(&id).plan.unwrap().identity.step, IdentityStep::Remembered);
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains(&format!("{}: ", copy.display())), "{log}");
}

/// engine.md "Pull request 4": before this, such a file planned with its identity and then failed Decide with
/// "no plan: ...".
#[test]
fn a_remembered_file_for_another_disc_plans_without_it() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")), format!(concat!(
        r#"{{"format":"lazymkv remembered v1","fingerprint":"FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF","#,
        r#""tmdb":{{"kind":"movie","id":900001}},"titles":[]}}"#))).unwrap();
    let id = run_to(&h, "Ejected");
    assert_ne!(h.record(&id).plan.unwrap().identity.step, IdentityStep::Remembered);
    assert!(!h.job_dir(&id).join("remembered.json").exists());
    let log = h.engine_log();
    assert!(log.contains(&format!("it remembers the disc FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF, not this disc ({fp})")), "{log}");
    assert!(log.contains(&format!("{id}: the remembered decision is refused: ")), "{log}");
}

/// engine.md "Pull request 4": a disc whose remembered identity differs from the search's top result plans with a
/// TMDb record for its own identity (the round's ChainInputs carries it, Ruling T4-R6).
#[test]
fn a_remembered_identity_other_than_the_search_top_result_plans_with_its_own_record() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")), format!(concat!(
        r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","#,
        r#""tmdb":{{"kind":"movie","id":900002}},"titles":[]}}"#), fp = fp)).unwrap();
    let remembered = TmdbIdentity { kind: TmdbKind::Movie, id: 900002 };
    h.http().answer(&record_url(remembered), 200, concat!(
        r#"{"id":900002,"title":"Synthetic Movie Remembered","original_title":"Synthetic Movie Remembered","#,
        r#""release_date":"2002-03-04","original_language":"en","runtime":119,"external_ids":{"imdb_id":"tt0900002"}}"#)
        .as_bytes());
    let id = run_to(&h, "Ejected");
    let urls: Vec<String> = h.http().requests().into_iter().map(|(url, _)| url).collect();
    assert!(urls.contains(&record_url(remembered)), "{urls:?}");
    assert!(!urls.contains(&record_url(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 })), "{urls:?}");
    let status = fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap();
    assert!(status.lines().any(|line| line == "tmdb movie/900002 200"), "{status}");
    let record: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("tmdb-record.json")).unwrap()).unwrap();
    assert_eq!(record["id"], json!(900002));
    let plan = h.record(&id).plan.unwrap();
    assert_eq!((plan.identity.step, plan.identity.tmdb), (IdentityStep::Remembered, Some(remembered)));
}

#[test]
fn a_remembered_file_of_another_major_version_is_ignored_and_reported_in_engine_log() {
    let h = harness(&[], json!({}));
    let fp = h.fingerprint("movie-direct");
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    fs::write(h.data().join("remembered").join(format!("{fp}.json")),
        format!(r#"{{"format":"lazymkv remembered v2","fingerprint":"{fp}","tmdb":{{"kind":"movie","id":900001}},"titles":[]}}"#)).unwrap();
    let id = run_to(&h, "Ejected");
    assert_ne!(h.record(&id).plan.unwrap().identity.step, IdentityStep::Remembered);
    assert!(!h.job_dir(&id).join("remembered.json").exists());
    assert!(h.engine_log().contains("lazymkv remembered v2"));
}

#[test]
fn with_tuning_evidence_on_every_makemkvcon_call_gets_debug_and_its_log_is_saved() {
    let h = harness(&[], json!({"keep_tuning_evidence": true}));
    let log = h.tools().join("MakeMKV_log.txt");
    fs::write(&log, b"debug KEY-123 line\n").unwrap();
    // FakeHost's clock is fixed, so dating the log 60 s after it makes the log newer than every call (S61).
    let after_start = std::time::UNIX_EPOCH + std::time::Duration::from_secs(h.host().now_unix() + 60);
    fs::File::options().write(true).open(&log).unwrap().set_modified(after_start).unwrap();
    h.host().set_debug_log(&log);
    h.host().set_app_key("KEY-123");
    let id = run_to(&h, "Ejected");
    let dir = h.job_dir(&id);
    let job_log = fs::read_to_string(dir.join("job.log")).unwrap();
    let makemkv_runs: Vec<&str> =
        job_log.lines().filter(|line| line.starts_with("run ") && line.contains("makemkvcon64")).collect();
    // The listing before the scan, the scan, the listing before the rip, the rip.
    assert_eq!(makemkv_runs.len(), 4, "{job_log}");
    assert!(makemkv_runs.iter().all(|line| line.split(' ').any(|arg| arg == "--debug")), "{job_log}");
    for run in ["drive-list.txt", "drive-list-2.txt", "scan.txt", "t00-00800/rip.txt"] {
        assert_eq!(fs::read(dir.join(format!("{run}.makemkv-debug.txt"))).unwrap(), b"debug [app_Key removed] line\n", "{run}");
    }
}

#[test]
fn a_missing_debug_log_only_writes_a_job_log_line() {
    let h = harness(&[], json!({"keep_tuning_evidence": true}));
    let log = h.tools().join("MakeMKV_log.txt");
    h.host().set_debug_log(&log);
    let id = run_to(&h, "Ejected");
    let dir = h.job_dir(&id);
    let job_log = fs::read_to_string(dir.join("job.log")).unwrap();
    let line = format!("scan.txt: the MakeMKV debug log was not saved: {}: no debug log was written", log.display());
    assert!(job_log.contains(&line), "{job_log}");
    assert!(!dir.join("scan.txt.makemkv-debug.txt").exists());
    assert!(events(&h, &id).contains(&Event::Ejected));
}

/// RP-1: every later listing is recorded as drive-list-<n>.txt.
#[test]
fn later_drive_listings_are_recorded_as_drive_list_n() {
    let h = harness(&[], json!({}));
    let id = run_to(&h, "Ejected");
    let dir = h.job_dir(&id);
    for run in ["drive-list.txt", "drive-list-2.txt"] {
        for suffix in ["", ".stderr", ".timing.jsonl", ".exit.json"] {
            assert!(dir.join(format!("{run}{suffix}")).is_file(), "{run}{suffix}");
        }
    }
    assert!(!dir.join("drive-list-3.txt").exists());
    let log = fs::read_to_string(dir.join("job.log")).unwrap();
    assert!(log.contains("drive listing 1: tok0 is index 0") && log.contains("drive listing 2: tok0 is index 0"), "{log}");
}

/// RP-2: a listing with no DRV line for the job's drive fails the scan as Unknown.
#[test]
fn a_missing_drive_index_fails_the_scan_naming_the_drive() {
    let h = harness(&[], json!({}));
    h.insert("tok1", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    h.wait("Failed", |h| h.transitions(&id).iter().any(|line| line.new.as_str() == "Failed"));
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Fingerprinted) });
    assert_eq!(record.message.as_deref(), Some("MakeMKV's drive listing has no drive tok1"));
    assert!(!h.job_dir(&id).join("scan.txt").exists());
}

/// Design part 5.3 and spec 10.4 (ruling at the final review): a drive listing that printed its final `MSG:5010` and
/// then hangs is killed by the exit wait and fails the scan as Unknown saying so; nothing is scanned with its index.
/// The exit wait is 10 s, so this test takes more than 10 s.
#[test]
fn a_drive_listing_killed_by_the_exit_wait_fails_the_scan() {
    let h = harness(&[], json!({}));
    end_hangs_after_10_s(&h);
    // The MakeMKV check at the engine's start used the first listing response; the job's listing prints every line of
    // drive-list.txt and then hangs.
    let scenario = r#"{"responses":[
 {"args_contain":["info","disc:9999"],"stdout":"drive-list.txt"},
 {"args_contain":["info","disc:9999"],"stdout":"drive-list.txt","hang_after_line":100},
 {"args_contain":["info","disc:0"],"stdout":"scan.txt","timing":"scan.txt.timing.jsonl"}]}"#;
    fs::write(h.tools().join("makemkvcon64.json"), scenario).unwrap();
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    let (started, cap) = (Instant::now(), Duration::from_secs(40) * ci_factor());
    let ended = |h: &Harness| h.transitions(&id).iter().any(|line| matches!(line.new.as_str(), "Failed" | "Scanned"));
    while !ended(&h) {
        assert!(started.elapsed() < cap, "no Failed or Scanned within {cap:?}: {:?}", h.transitions(&id));
        std::thread::sleep(Duration::from_millis(20));
    }
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Fingerprinted) });
    let message = "makemkvcon did not exit within exit_wait_min of its final message and was killed";
    assert_eq!(record.message.as_deref(), Some(message));
    assert!(h.job_dir(&id).join("drive-list.txt").is_file());
    assert!(!h.job_dir(&id).join("scan.txt").exists());
}

/// RP-3: a missing appdata.tar waits in AwaitingTool.
#[test]
fn a_missing_appdata_tar_waits_for_makemkvcon() {
    let h = harness(&[], json!({}));
    fs::remove_file(h.tools().join("appdata.tar")).unwrap();
    let id = run_to(&h, "AwaitingTool");
    let record = h.record(&id);
    assert_eq!(record.state, State::AwaitingTool { return_to: Box::new(State::Fingerprinted) });
    let message = record.message.unwrap_or_default();
    assert!(message.contains("appdata.tar"), "{message}");
    assert!(!h.job_dir(&id).join("job.mmcp.xml").exists() && !h.job_dir(&id).join("scan.txt").exists());
}

/// RP-5: the engine, not the driver, retries a scan past its limit, after a fresh drive listing. The hanging scan is
/// killed only at a scan limit of 10 s, so this test takes more than 10 s and waits with `run_until`'s 60 s cap (PF-5).
#[test]
fn a_scan_past_its_limit_is_killed_listed_again_and_retried_once() {
    let h = harness(&["movie-direct-scan-hang"], json!({}));
    end_hangs_after_10_s(&h);
    h.settle();
    let before = runs(&h, "makemkvcon64", "0");
    h.insert("tok0", "movie-direct");
    h.run_until("Ejected");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    // The hanging scan and the retry, both counted under their first matching response.
    assert_eq!(runs(&h, "makemkvcon64", "1"), 2);
    assert_eq!(runs(&h, "makemkvcon64", "3"), 1, "one rip");
    assert_eq!(runs(&h, "makemkvcon64", "0"), before + 3, "a listing before each scan and before the rip");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert_eq!(log.lines().filter(|line| line.starts_with("run scan.txt:")).count(), 2, "{log}");
}
