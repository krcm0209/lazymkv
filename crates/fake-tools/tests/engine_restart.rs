//! Restarts over the stand-in tools (design part 5.10, L1, L1a; Ruling S12).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::Client;

use lazymkv_core::job::{
    job_lookup, Action, Event, Failure, FailureClass, Held, JobLookup, NotifyEvent, OutputCause, State, Tool,
    WaitReason,
};
use lazymkv_core::record::{JobRecord, Transition};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::ReviewDoc;
use lazymkv_core::settings::Settings;
use lazymkv_core::ustar::ustar_entry;
use lazymkv_dev::cmd::decide::{decide_doc, read_decide_inputs, rec_folder};
use lazymkv_dev::cmd::plan::PlanOptions;
use lazymkv_dev::evidence::Ctx;
use lazymkv_dev::pyjson::{dumps, Style};
use lazymkv_engine::testkit::{ci_factor, patient_limits, Harness};
use lazymkv_platform::{Reach, Spawn};
use lazymkv_tools::{exe_name, Limits};
use serde_json::json;

/// The disc of the base scenario, as Task 22's Harness::insert names it.
const DISC: &str = "movie-direct";
const FINAL: &str = "Synthetic Movie (2001) {tmdb-900001}/Synthetic Movie (2001) {tmdb-900001} - 1080p.mkv";
const KEY: &str = "t00-00800";

fn settings() -> serde_json::Value {
    json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1})
}

fn harness(scenarios: &[&str], settings: serde_json::Value) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), scenarios, settings)
}

fn job_ids(h: &Harness) -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(h.data().join("jobs")).map_or(vec![], |dir| {
        dir.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    });
    ids.sort();
    ids
}

fn only_job(h: &Harness) -> String {
    let ids = job_ids(h);
    assert_eq!(ids.len(), 1, "{ids:?}");
    ids[0].clone()
}

fn transitions(dir: &Path) -> Vec<Transition> {
    fs::read_to_string(dir.join("transitions.jsonl")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn state_json(dir: &Path) -> JobRecord {
    serde_json::from_slice(&fs::read(dir.join("state.json")).unwrap()).unwrap()
}

fn final_path(h: &Harness) -> PathBuf { h.library().join(FINAL) }

/// Rewrites `<job>/<file>` with its `fetched_at` set to 2026-01-01, past the six-month limit on the harness's date
/// (2026-10-23).
fn stale(h: &Harness, id: &str, file: &str) {
    let path = h.job_dir(id).join(file);
    let mut copy: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    copy["fetched_at"] = json!("2026-01-01");
    fs::write(&path, serde_json::to_vec_pretty(&copy).unwrap()).unwrap();
}

fn root(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

/// Waits until the job's state.json is in Failed or Filed, the two ends File can reach.
fn wait_for_file_end(h: &Harness, id: &str) -> JobRecord {
    h.wait("File's end", |h| matches!(h.state_of(id).as_str(), "Failed" | "Filed"));
    state_json(&h.job_dir(id))
}

#[test]
fn a_restart_in_each_state_of_the_path_still_reaches_filed() {
    for state in ["Detected", "Fingerprinted", "Scanned", "Planned", "Ripping", "RipVerified", "Ejected", "Inspecting",
                  "Decided", "Remuxing", "Verified"] {
        let h = harness(&["movie-direct"], settings());
        h.insert("tok0", DISC);
        h.run_until(state);
        h.restart();
        h.run_until("Filed");
        let dir = h.job_dir(&only_job(&h));
        let lines = transitions(&dir);
        assert!(lines.iter().any(|t| matches!(t.event, Some(Event::EngineRestart { .. }))), "{state}");
        assert_eq!(lines.last().unwrap().new, State::Filed, "{state}");
        assert_eq!(fs::read(final_path(&h)).unwrap().len(), 16, "{state}");
        assert!(fs::read_dir(h.library().join(".lazymkv-partial")).unwrap().next().is_none(), "{state}");
    }
}

#[test]
fn a_restart_after_a_lost_last_transition_line_resumes_from_state_json_and_appends_after_it() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Ripping");
    let dir = h.job_dir(&only_job(&h));
    let text = fs::read_to_string(dir.join("transitions.jsonl")).unwrap();
    let kept: Vec<&str> = text.lines().collect::<Vec<_>>()[..text.lines().count() - 1].to_vec();
    let kept_text: String = kept.iter().map(|l| format!("{l}\n")).collect();
    fs::write(dir.join("transitions.jsonl"), &kept_text).unwrap();
    assert_eq!(state_json(&dir).state, State::Ripping);

    h.restart();
    h.run_until("Filed");
    let after = fs::read_to_string(dir.join("transitions.jsonl")).unwrap();
    assert!(after.starts_with(&kept_text));
    let lines = transitions(&dir);
    let resumed = &lines[kept.len()];
    assert_eq!(resumed.event, Some(Event::EngineRestart { disc_present: true }));
    assert_eq!(resumed.old, Some(State::Ripping));
    assert_eq!(resumed.new, State::Ripping);
    assert_eq!(resumed.actions, vec![Action::EmptyTitleDirectory, Action::RipTitle]);
    assert_eq!(lines.last().unwrap().new, State::Filed);
}

/// RP-8: the next append first restores a torn last line's newline, so every line still parses.
#[test]
fn a_torn_last_line_gets_its_newline_before_the_next_append() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Ripping");
    let dir = h.job_dir(&only_job(&h));
    let text = fs::read_to_string(dir.join("transitions.jsonl")).unwrap();
    fs::write(dir.join("transitions.jsonl"), text.strip_suffix('\n').unwrap()).unwrap();

    h.restart();
    h.run_until("Filed");
    assert!(fs::read_to_string(dir.join("transitions.jsonl")).unwrap().starts_with(&text));
    // `transitions` parses every line, so a joined line fails here.
    assert_eq!(transitions(&dir).last().unwrap().new, State::Filed);
}

#[test]
fn a_held_job_stays_held_after_a_restart() {
    let h = harness(&["movie-direct"], settings());
    fs::create_dir_all(final_path(&h).parent().unwrap()).unwrap();
    fs::write(final_path(&h), b"owner's").unwrap();
    h.insert("tok0", DISC);
    h.run_until("NeedsReview");
    let dir = h.job_dir(&only_job(&h));
    let before = fs::read(dir.join("transitions.jsonl")).unwrap();
    h.restart();
    assert_eq!(fs::read(dir.join("transitions.jsonl")).unwrap(), before);
    assert_eq!(state_json(&dir).state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"owner's");
}

/// RF-R2: a sheet that was asked for before a restart can be answered after it: the stamp is made of the job's files,
/// so the engine makes the same one again, for the held job and, once its answer is saved, for the filed one.
#[test]
fn the_stamp_survives_a_restart() {
    let h = harness(&["movie-direct", "movie-direct-two-subs"], settings());
    let (id, target) = common::hold_two_subs(&h);
    let stamp = |h: &Harness| {
        let mut c = Client::open(h);
        c.snapshot();
        let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
        doc.stamp.expect("the sheet has a stamp")
    };
    let held = stamp(&h);
    h.restart();
    assert_eq!(stamp(&h), held);
    fs::remove_file(&target).unwrap();
    common::file_with_both_subtitles(&h, &id);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "stamp": held}));
    common::wait_filed(&h, &id);
    let filed = stamp(&h);
    assert_ne!(filed, held);
    h.restart();
    assert_eq!(stamp(&h), filed);
}

/// T36-R26: a copy whose scan fails with no title to rip directly fails with its disc left in (Z28); at a restart that
/// disc is noted as handled, so nothing starts for it.
#[test]
fn a_disc_left_in_after_a_copy_that_cannot_be_scanned_starts_nothing_at_a_restart() {
    let scenarios = ["movie-direct", "movie-direct-copy-plan", "movie-direct-copy", "movie-direct-copy-scan-crash"];
    let h = harness(&scenarios, common::copy_only());
    h.insert("tok0", DISC);
    h.run_until("Failed");
    let id = only_job(&h);
    let copying = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Copying) };
    assert_eq!(state_json(&h.job_dir(&id)).state, copying);
    let before = fs::read(h.job_dir(&id).join("transitions.jsonl")).unwrap();
    let ejects = h.ejector().calls().len();
    h.restart();
    h.settle();
    assert_eq!(job_ids(&h), vec![id.clone()]);
    assert_eq!(fs::read(h.job_dir(&id).join("transitions.jsonl")).unwrap(), before);
    assert_eq!(h.ejector().calls().len(), ejects);
    let drives: serde_json::Value = serde_json::from_slice(&fs::read(h.data().join("drives.json")).unwrap()).unwrap();
    assert_eq!(drives["drives"]["tok0"]["handled"], json!(true));
}

#[test]
fn a_disc_left_in_after_a_failed_eject_starts_nothing_at_a_restart() {
    let h = harness(&["movie-direct"], settings());
    h.ejector().fail_next("stuck");
    h.insert("tok0", DISC);
    h.run_until("Filed");
    let id = only_job(&h);
    assert!(transitions(&h.job_dir(&id)).iter().any(|t| t.event == Some(Event::EjectFailed)));
    let before = fs::read(h.job_dir(&id).join("transitions.jsonl")).unwrap();
    let ejects = h.ejector().calls().len();
    h.restart();
    h.settle();
    assert_eq!(job_ids(&h), vec![id.clone()]);
    assert_eq!(fs::read(h.job_dir(&id).join("transitions.jsonl")).unwrap(), before);
    assert_eq!(h.ejector().calls().len(), ejects);
    let drives: serde_json::Value = serde_json::from_slice(&fs::read(h.data().join("drives.json")).unwrap()).unwrap();
    assert_eq!(drives["drives"]["tok0"]["handled"], json!(true));
}

#[test]
fn a_restart_after_a_late_answer_decides_with_the_refreshed_identity() {
    let h = harness(&["movie-direct", "movie-direct-lookup-late"], settings());
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC);
    h.run_until("Inspecting");
    let dir = h.job_dir(&only_job(&h));
    assert!(fs::read_to_string(dir.join("lookup-status.txt")).unwrap().contains("dischash 404"));
    assert!(state_json(&dir).plan.unwrap().identity.lookup_pending, "the refresh before Decide has not run yet");
    h.restart();
    h.run_until("Filed");
    let record = state_json(&dir);
    assert!(!record.plan.unwrap().identity.lookup_pending);
    assert_eq!(Path::new(&record.titles[0].filed.as_ref().unwrap().path), final_path(&h).as_path());
}

#[test]
fn a_rebuilt_remux_promise_counts_against_another_jobs_rip_check() {
    // One volume for staging and the library. A's rip check needs 4301 + 4301 (S54) and passes; A's Remux step,
    // resumed at the restart, replaces the rebuilt estimate 4301 with write_bytes_needed(16) = 17
    // (`refine_remux_promise`, engine.md:585). B's identical check needs 8619 with the refined 17 and 12903 with the
    // estimate, so with 8618 free it waits with either, whatever the timing; with no promise from A it would need 8602
    // and pass.
    let h = harness(&["movie-direct", "movie-direct-remux-hang"], settings());
    // A's remux hangs without a progress line and must outlast the restart and B's check.
    common::hold_without_watchdogs(&h);
    let (staging, movies) = (h.staging().to_str().unwrap().to_string(), h.library().to_str().unwrap().to_string());
    h.shares().same_volume(&staging, &movies);
    h.shares().set_free(&staging, 8618);
    h.shares().set_free(&movies, 8618);
    h.insert("tok0", DISC);
    h.run_until("Remuxing");
    let a = only_job(&h);
    h.restart();
    h.scan_waits_for_lookups(false);
    h.insert("tok0", "disc-b");
    h.wait("B waits for space", |h| h.job_ids().iter().any(|id| *id != a && h.state_of(id) == "AwaitingSpace"));
    assert_eq!(h.state_of(&a), "Remuxing");
}

/// Ruling T3-17-a (PR #14 review round 1, R21): A's Remux step, resumed at the restart, replaces the rebuilt estimate
/// 4301 with write_bytes_needed(16) = 17 before it spawns the copy, so B's rip check, which starts after
/// that spawn, needs 8602 + 17 = 8619 and passes with exactly that free; with the estimate it would need 12903 and wait.
/// With the test above, it pins A's resumed promise at exactly 17.
#[test]
fn a_resumed_remux_step_refines_the_rebuilt_promise_before_another_jobs_rip_check() {
    let h = harness(&["movie-direct", "movie-direct-remux-hang"], settings());
    // A's remux hangs without a progress line and must outlast the restart and B's check.
    common::hold_without_watchdogs(&h);
    let (staging, movies) = (root(h.staging()), root(h.library()));
    h.shares().same_volume(&staging, &movies);
    h.shares().set_free(&staging, 8619);
    h.shares().set_free(&movies, 8619);
    h.insert("tok0", DISC);
    h.run_until("Remuxing");
    let a = only_job(&h);
    h.restart();
    h.scan_waits_for_lookups(false);
    h.wait("A's remux to start", |h| !common::remuxes_run(h).is_empty());
    h.insert("tok0", "disc-b");
    // B's first SpaceOk or SpaceShort is its rip check's answer.
    let b_check = |h: &Harness| {
        h.job_ids().into_iter().filter(|id| *id != a).flat_map(|id| h.transitions(&id)).find_map(|line| {
            line.event.filter(|event| matches!(event, Event::SpaceOk | Event::SpaceShort))
        })
    };
    h.wait("B's rip check", |h| b_check(h).is_some());
    assert_eq!(b_check(&h), Some(Event::SpaceOk));
    assert_eq!(h.state_of(&a), "Remuxing");
}

/// engine.md:590 (V7): a restart into Remuxing runs DeletePartialFile and Remux, and each asks `reach` of the title's
/// library root before it touches the share, so with the share not answering nothing there is deleted or written and
/// the job waits in AwaitingShare (ShareLost, T35-R14), naming the share and the way out.
#[test]
fn a_restart_into_remuxing_with_the_library_share_lost_waits_without_writing() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Remuxing");
    let id = only_job(&h);
    let library = root(h.library());
    let partial = h.library().join(".lazymkv-partial").join(format!("{id}-t00-00800.mkv.partial"));
    fs::create_dir_all(partial.parent().unwrap()).unwrap();
    fs::write(&partial, b"sentinel").unwrap();
    h.shares().set_reach(&library, Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    let record = state_json(&h.job_dir(&id));
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Remuxing) });
    let why = format!(
        "t00-00800: the library share holding {library} does not answer (cable out); the remux was not started, and it \
         runs once the share answers"
    );
    assert_eq!(record.message.as_deref(), Some(why.as_str()));
    assert_eq!(fs::read(&partial).unwrap(), b"sentinel");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let kept = format!(
        "t00-00800: the library share holding {library} does not answer (cable out); the partial file {} was not deleted",
        partial.display()
    );
    assert!(log.contains(&kept), "{log}");
}

#[test]
fn a_disc_already_in_a_drive_is_an_arrival_at_start() {
    let h = harness(&["movie-direct"], json!({"keep_tuning_evidence": false, "drive_settle_s": 0,
                                                   "drive_ready_timeout_s": 1, "file_phase_concurrency": 0}));
    h.insert("tok0", DISC);
    h.restart(); // the settings problem keeps the arrival waiting; no job folder exists
    h.settle();
    assert!(job_ids(&h).is_empty());
    let path = h.data().join("settings.json");
    let mut stored: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    stored["file_phase_concurrency"] = json!(1);
    fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
    h.restart();
    h.run_until("Filed");
    assert_eq!(job_ids(&h).len(), 1);
}

#[test]
fn a_restart_in_verified_with_the_file_already_filed_feeds_file_done() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = only_job(&h);
    let partial = fs::read_dir(h.library().join(".lazymkv-partial")).unwrap().next().unwrap().unwrap().path();
    fs::create_dir_all(final_path(&h).parent().unwrap()).unwrap();
    fs::rename(&partial, final_path(&h)).unwrap();
    h.restart();
    h.run_until("Filed");
    let lines = transitions(&h.job_dir(&id));
    let n = lines.len();
    assert_eq!(lines[n - 2].event, Some(Event::EngineRestart { disc_present: false }));
    assert_eq!(lines[n - 1].event, Some(Event::FileDone));
    let record = state_json(&h.job_dir(&id));
    let filed = record.titles[0].filed.as_ref().unwrap();
    assert_eq!(Path::new(&filed.path), final_path(&h).as_path());
    assert_eq!(filed.size, 16);
    assert!(record.filed_unix.is_some());
}

/// Ruling T32-E8 (phase 3 design, part 6.7; P3-T11): after a restart in Verified with the partial file gone and a file
/// of another size at the final path, the job is held with path_collision instead of failing, and that file is kept.
#[test]
fn a_restart_in_verified_with_another_size_at_the_final_path_holds_with_path_collision() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = only_job(&h);
    let partial = fs::read_dir(h.library().join(".lazymkv-partial")).unwrap().next().unwrap().unwrap().path();
    fs::remove_file(partial).unwrap();
    fs::create_dir_all(final_path(&h).parent().unwrap()).unwrap();
    fs::write(final_path(&h), b"abc").unwrap();
    h.restart();
    h.run_until("NeedsReview");
    let last = transitions(&h.job_dir(&id)).pop().unwrap();
    assert!(
        matches!(&last.event, Some(Event::FileCollided { reasons }) if reasons.contains(&ReviewReason::PathCollision)),
        "{:?}",
        last.event
    );
    let record = state_json(&h.job_dir(&id));
    assert_eq!(record.collisions.iter().map(PathBuf::from).collect::<Vec<_>>(), vec![final_path(&h)]);
    assert_eq!(fs::read(final_path(&h)).unwrap(), b"abc");
}

/// Off Windows only (S13): there `rename_no_replace` is a hard link then a remove, and on Windows one `MoveFileExW`,
/// so the half state cannot arise there and a hard link at the final path is a collision (Ruling T3-4-b).
/// Design part 6.5 with `rename_no_replace`'s two steps (hard link, then remove): a stop between them leaves both names
/// on one file, and File after the restart removes the partial name and records the filed file, with no collision.
#[cfg(not(windows))]
#[test]
fn a_restart_after_a_rename_stopped_between_link_and_remove_finishes_it() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = only_job(&h);
    let partial = fs::read_dir(h.library().join(".lazymkv-partial")).unwrap().next().unwrap().unwrap().path();
    fs::create_dir_all(final_path(&h).parent().unwrap()).unwrap();
    fs::hard_link(&partial, final_path(&h)).unwrap();
    h.restart();
    h.run_until("Filed");
    assert!(!partial.exists());
    assert_eq!(fs::read(final_path(&h)).unwrap().len(), 16);
    let record = state_json(&h.job_dir(&id));
    assert!(record.collisions.is_empty(), "{:?}", record.collisions);
    assert_eq!(record.titles[0].filed.as_ref().unwrap().size, 16);
}

/// Review round 1, V5 (spec 7, 10.1, 10.2; RR1-8): a restart in Ripping while the staging share is gone fails the
/// emptying of the title's folder as Output { ShareUnreachable }, so the job waits in AwaitingShare to return to
/// Ripping and a reinserted disc resumes it instead of starting a new job.
#[test]
fn a_restart_in_ripping_with_the_staging_share_gone_waits_in_awaiting_share() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Ripping");
    let id = only_job(&h);
    fs::write(h.staging().join(&id), b"").unwrap();
    h.shares().set_reach(&root(h.staging()), Reach::Unreachable("gone".into()));
    h.restart();
    // Not `run_until`: it stops before the transition's actions, the waiting notification among them.
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    h.settle();
    let lines = transitions(&h.job_dir(&id));
    let at = lines.iter().position(|t| matches!(t.event, Some(Event::EngineRestart { .. }))).expect("a restart line");
    assert_eq!(lines[at].actions, vec![Action::EmptyTitleDirectory, Action::RipTitle]);
    let unreachable = Failure { class: FailureClass::Output, output: Some(OutputCause::ShareUnreachable) };
    assert_eq!(lines[at + 1].event, Some(Event::TitleRipFailed { failure: unreachable }));
    assert_eq!(lines[at + 1].new, State::AwaitingShare { return_to: Box::new(State::Ripping) });
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|n| n.event).collect();
    assert!(sent.contains(&NotifyEvent::Waiting { reason: WaitReason::Share }), "{sent:?}");
    assert!(!sent.iter().any(|e| matches!(e, NotifyEvent::Failed { .. })), "{sent:?}");
    let state = state_json(&h.job_dir(&id)).state;
    assert_eq!(job_lookup(&[(id.clone(), state, false)]), JobLookup::Resume(id));
}

/// The base scenario's job waiting in AwaitingShare, its staging root not answering, before the engine is started
/// again; returns the harness and the job.
fn waiting_for_the_share_then_restarted() -> (Harness, String) {
    let h = harness(&["movie-direct"], settings());
    h.shares().set_reach(&root(h.staging()), Reach::Unreachable("gone".into()));
    h.insert("tok0", DISC);
    h.wait("AwaitingShare", |h| h.job_ids().iter().any(|id| h.state_of(id) == "AwaitingShare"));
    h.settle();
    let id = only_job(&h);
    assert_eq!(h.timers().pending(), vec![lazymkv_engine::SHARE_CHECK_MINUTES]);
    h.restart();
    h.settle();
    (h, id)
}

/// Review Focus 3, T35-R18: a restart loses every timer, so it arms the timed check of a job that waits.
#[test]
fn a_restart_arms_the_check_of_a_waiting_job() {
    let (h, id) = waiting_for_the_share_then_restarted();
    assert_eq!(h.state_of(&id), "AwaitingShare");
    assert_eq!(h.timers().pending(), vec![lazymkv_engine::SHARE_CHECK_MINUTES]);
}

/// Review Focus 3, T35-R18: after a restart while the job waits for the share, the share comes back and the job's
/// timed check returns it, with no request, and it is filed.
#[test]
fn a_restart_while_waiting_for_the_share_returns_by_itself() {
    let (h, id) = waiting_for_the_share_then_restarted();
    h.shares().set_reach(&root(h.staging()), Reach::Reachable);
    h.timers().fire_lasting(lazymkv_engine::SHARE_CHECK_MINUTES);
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    h.settle();
    assert!(transitions(&h.job_dir(&id)).iter().any(|t| t.event == Some(Event::ShareBack)));
}

/// Review round 1, V7 (design part 6.1; RR1-9): File asks `reach` of the library root before it touches any path, so a
/// library share that does not answer at a restart in Verified makes the job wait in AwaitingShare (ShareLost,
/// T35-R14) naming the share, the title and the way out, renames nothing and records no collision. The retry that
/// files it is `engine_ipc.rs`'s `file_with_the_library_share_lost_waits_naming_the_share_and_a_retry_files_it`.
#[test]
fn file_asks_the_library_share_before_touching_the_partial() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = only_job(&h);
    let partial = fs::read_dir(h.library().join(".lazymkv-partial")).unwrap().next().unwrap().unwrap().path();
    h.shares().set_reach(&root(h.library()), Reach::Unreachable("cable out".into()));
    h.restart();
    h.wait("File's end", |h| matches!(h.state_of(&id).as_str(), "AwaitingShare" | "Failed" | "Filed"));
    h.settle();
    let record = state_json(&h.job_dir(&id));
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Verified) });
    assert!(partial.is_file());
    assert!(!final_path(&h).exists());
    let message = record.message.unwrap_or_default();
    for part in ["cable out", "t00-00800", "the job files it once the share answers"] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert!(!message.contains("is gone"), "{message}");
    assert!(record.collisions.is_empty(), "{:?}", record.collisions);
}

/// Restores a folder's mode when the test ends, so the harness can remove its scratch folder.
#[cfg(unix)]
struct RestoreMode(PathBuf);

#[cfg(unix)]
impl Drop for RestoreMode {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

/// Review round 1, V7: a partial file whose metadata cannot be read is not "gone": File fails naming it and the error.
/// Unix only (mode 0o000 on the partial folder); skipped as root, which the mode does not stop.
#[cfg(unix)]
#[test]
fn a_partial_that_cannot_be_read_fails_file_naming_the_error_not_gone() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = only_job(&h);
    let folder = h.library().join(".lazymkv-partial");
    let partial = fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    let _restore = RestoreMode(folder.clone());
    if fs::metadata(&partial).is_ok() {
        return; // root reads through mode 0o000
    }
    h.restart();
    let record = wait_for_file_end(&h, &id);
    assert!(matches!(record.state, State::Failed { .. }), "{:?}", record.state);
    let message = record.message.unwrap_or_default();
    assert!(message.contains(&partial.display().to_string()), "{message}");
    assert!(message.contains("was not checked") && !message.contains("is gone"), "{message}");
}

/// Review round 1, V7: a final path whose folder cannot be read does not "hold no file": with the partial file gone,
/// File fails naming the final path and records no collision. Unix only, as above.
#[cfg(unix)]
#[test]
fn an_unreadable_final_folder_fails_file_naming_the_final_path_not_holds_no_file() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Verified");
    let id = only_job(&h);
    let partial = fs::read_dir(h.library().join(".lazymkv-partial")).unwrap().next().unwrap().unwrap().path();
    fs::remove_file(partial).unwrap();
    let film = final_path(&h).parent().unwrap().to_path_buf();
    fs::create_dir_all(&film).unwrap();
    fs::set_permissions(&film, fs::Permissions::from_mode(0o000)).unwrap();
    let _restore = RestoreMode(film.clone());
    if fs::read_dir(&film).is_ok() {
        return; // root reads through mode 0o000
    }
    h.restart();
    let record = wait_for_file_end(&h, &id);
    assert!(matches!(record.state, State::Failed { .. }), "{:?}", record.state);
    let message = record.message.unwrap_or_default();
    assert!(message.contains(&final_path(&h).display().to_string()), "{message}");
    assert!(message.contains("was not checked") && !message.contains("holds no file"), "{message}");
    assert!(record.collisions.is_empty(), "{:?}", record.collisions);
}

/// Review round 1, V12 (spec 6.2 step 7, design part 7.3; RR1-13): a title's failed verifications are counted in
/// state.json, so a restart between the first and the second failure rips the title only once more, not twice.
#[test]
fn a_restart_after_a_first_verify_failure_rips_the_title_only_once_more() {
    let h = harness(&["movie-direct", "movie-direct-verify-twice"], settings());
    h.insert("tok0", DISC);
    h.run_until_event("the first TitleVerifyFailed", |event| {
        matches!(event, Event::TitleVerifyFailed { second: false, .. })
    });
    let dir = h.job_dir(&only_job(&h));
    let title = state_json(&dir).titles[0].clone();
    assert_eq!((title.attempts, title.verify_failures), (1, 1));
    h.restart();
    h.run_until("Ejected");
    let lines = transitions(&dir);
    assert!(lines.iter().any(|t| matches!(t.event, Some(Event::EngineRestart { .. }))));
    let failed: Vec<Event> =
        lines.into_iter().filter_map(|t| t.event).filter(|e| matches!(e, Event::TitleVerifyFailed { .. })).collect();
    let expected = vec![
        Event::TitleVerifyFailed { second: false, last: true },
        Event::TitleVerifyFailed { second: true, last: true },
    ];
    assert_eq!(failed, expected);
    let title = state_json(&dir).titles[0].clone();
    assert_eq!((title.attempts, title.verify_failures), (2, 2));
    assert_eq!(title.rip_reviews, vec![ReviewReason::VerifyFailed]);
    assert!(dir.join("t00-00800/attempt-1").is_dir());
    assert!(!dir.join("t00-00800/attempt-2").exists());
}

/// Sets or clears the read-only attribute of every file under `root` (on Unix, every write bit).
#[allow(clippy::permissions_set_readonly_false)]
fn set_read_only(root: &Path, read_only: bool) -> std::io::Result<()> {
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir() {
            set_read_only(&path, read_only)?;
        } else {
            let mut permissions = fs::metadata(&path)?.permissions();
            permissions.set_readonly(read_only);
            fs::set_permissions(&path, permissions)?;
        }
    }
    Ok(())
}

/// Makes a volume's files writable again when the test ends, so the harness can remove its scratch folder.
struct Writable(PathBuf);

impl Drop for Writable {
    fn drop(&mut self) {
        let _ = set_read_only(&self.0, false);
    }
}

/// Review round 1, V10 end to end (S29): a stop during the recording leaves the job in Detected with its first line
/// only, after the recording wrote its nav copies. The restart records the disc again into the same folder, and a
/// disc whose files are read-only no longer makes that second snapshot fail.
#[test]
fn a_restart_in_detected_after_a_finished_recording_fingerprints_again() {
    let h = harness(&["movie-direct"], settings());
    let volume = h.volume_root(DISC);
    let _writable = Writable(volume.clone());
    set_read_only(&volume, true).unwrap();
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    assert!(dir.join("nav/BDMV/index.bdmv").is_file());
    let mut record = state_json(&dir);
    record.state = State::Detected;
    fs::write(dir.join("state.json"), serde_json::to_vec(&record).unwrap()).unwrap();
    let text = fs::read_to_string(dir.join("transitions.jsonl")).unwrap();
    fs::write(dir.join("transitions.jsonl"), format!("{}\n", text.lines().next().unwrap())).unwrap();
    h.restart();
    h.run_until("Filed");
    let lines = transitions(&dir);
    let at = lines.iter().position(|t| t.event == Some(Event::EngineRestart { disc_present: true })).expect("a restart");
    assert_eq!(lines[at].old, Some(State::Detected));
    assert_eq!(lines[at + 1].event, Some(Event::FingerprintDone));
    let log = fs::read_to_string(dir.join("job.log")).unwrap_or_default();
    assert!(!log.contains("could not be written"), "{log}");
}

#[test]
fn a_decide_after_restart_reads_its_inputs_back_with_devs_readers() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Decided");
    let dir = h.job_dir(&only_job(&h));
    let key = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.join("decide.json").is_file()).unwrap();
    let first = fs::read(key.join("decide.json")).unwrap();
    h.restart();
    h.run_until("Filed");
    assert!(fs::read_to_string(dir.join("job.log")).unwrap().contains(
        "decide inputs read back from the job folder with lazymkv-dev's readers (design part 5.10)"));
    assert_eq!(fs::read(key.join("decide.json")).unwrap(), first);
}

/// FM-9, FM-R28: a job that was ripped while `mkvmerge` still read the rips goes on after the update: its title's
/// header is read back for the decision, and `ffprobe` reads the rip before the remux. The engine is stopped when the
/// files are swapped.
#[test]
fn a_restart_reads_mkvmerges_header_in_place_of_ffprobes() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Decided");
    let id = only_job(&h);
    let dir = h.job_dir(&id);
    let first = fs::read(dir.join("t00-00800/decide.json")).unwrap();
    common::swap_header(&h, &id, "t00-00800");
    h.restart();
    h.run_until("Filed");
    let log = fs::read_to_string(dir.join("job.log")).unwrap();
    assert!(log.contains("decide inputs read back from the job folder with lazymkv-dev's readers (design part 5.10)"));
    assert_eq!(fs::read(dir.join("t00-00800/decide.json")).unwrap(), first);
    assert_read_again_before_the_remux(&h, &id);
}

/// The rip's header was read twice: when the title was ripped, and once more right before the remux, since the job had
/// `mkvmerge`'s alone (FM-R28).
fn assert_read_again_before_the_remux(h: &Harness, id: &str) {
    let folder = h.job_dir(id).join(KEY);
    assert_eq!(fs::read(folder.join("header.json")).unwrap(), fs::read(h.tools().join("header-raw.json")).unwrap());
    assert!(folder.join("mkvmerge.json").is_file());
    let mut runs = h.spawns();
    runs.retain(|spawn| !spawn.args.iter().any(|arg| arg.ends_with("-version")));
    let reads: Vec<usize> = (0..runs.len()).filter(|&at| is_header_read(&runs[at])).collect();
    assert_eq!(reads.len(), 2, "{runs:?}");
    let remux = common::remuxes_run(h).swap_remove(0);
    assert_eq!(runs.get(reads[1] + 1).map(|run| &run.args), Some(&remux.args), "{runs:?}");
}

/// Whether `ffprobe` reads the header of the title's rip.
fn is_header_read(spawn: &Spawn) -> bool {
    ["stream_disposition", "title_t00.mkv"].iter().all(|needle| spawn.args.iter().any(|arg| arg.contains(needle)))
}

/// FM-R28: a job that an older engine ripped and held is approved and filed, without a second rip. All that it has of
/// the rip's header is `mkvmerge`'s, which counts one chapter more than `ffprobe`; the finished file has as many as
/// `ffprobe` counts.
#[test]
fn a_held_job_of_an_older_engine_is_filed() {
    let h = harness(&["movie-direct", "movie-direct-two-subs"], settings());
    let id = common::held(&h, DISC);
    common::swap_header(&h, &id, KEY);
    common::file_with_both_subtitles(&h, &id);
    for headers in [common::RAW_HEADERS, common::PARTIAL_HEADERS] {
        let ident = fs::read(h.tools().join(headers[0])).unwrap();
        let mut ident: serde_json::Value = serde_json::from_slice(&ident).unwrap();
        assert_eq!(ident["chapters"][0]["num_entries"], json!(12));
        ident["chapters"][0]["num_entries"] = json!(11);
        common::write_header(&h, headers, &ident);
    }
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    let record = wait_for_file_end(&h, &id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    assert!(final_path(&h).is_file());
    assert_eq!(common::rips(&h), [KEY]);
    assert_read_again_before_the_remux(&h, &id);
}

/// The job of `h`'s disc, ripped by an older engine and about to be remuxed, with the engine stopped: its ID.
fn old_job_before_its_remux(h: &Harness) -> String {
    h.insert("tok0", DISC);
    h.run_until("Remuxing");
    let id = only_job(h);
    common::swap_header(h, &id, KEY);
    id
}

/// FM-R28: a rip that cannot be read before the remux ends the step as a failed copy does: the job fails, or waits for
/// the share when staging does not answer. No half header stays, which would be taken for the rip's from then on, so
/// the job goes on once the rip can be read.
#[test]
fn an_old_rip_that_cannot_be_read_stops_the_remux() {
    for lost in [false, true] {
        let h = harness(&["movie-direct"], settings());
        let id = old_job_before_its_remux(&h);
        common::header_answer(&h, "title_t00.mkv", |header| header["exit_code"] = json!(1));
        let staging = root(h.staging());
        let loss = common::lose_at_spawn(&h, &["stream_disposition", "title_t00.mkv"]);
        h.restart();
        let failed = Box::new(State::Remuxing);
        let (state, message) = if lost {
            loss.lose(&h, &staging);
            let message = format!("ffprobe exited with code 1; {staging} does not answer (gone)");
            (State::AwaitingShare { return_to: failed }, message)
        } else {
            drop(loss);
            (State::Failed { class: FailureClass::Unknown, from: failed }, "ffprobe exited with code 1".to_string())
        };
        h.wait("the step's end", |h| h.state_of(&id) == state.as_str());
        h.settle();
        let record = h.record(&id);
        assert_eq!((&record.state, record.message.as_deref()), (&state, Some(message.as_str())));
        let folder = h.job_dir(&id).join(KEY);
        assert!(!folder.join("header.json").exists() && folder.join("mkvmerge.json").is_file());
        assert!(common::remuxes_run(&h).is_empty());
        common::header_answer(&h, "title_t00.mkv", |header| header["exit_code"] = json!(0));
        h.shares().set_reach(&staging, Reach::Reachable);
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("retry", json!({"job": id}));
        let record = wait_for_file_end(&h, &id);
        assert_eq!(record.state, State::Filed, "lost: {lost}: {:?}", record.message);
        assert!(folder.join("header.json").is_file());
    }
}

/// A half header that an engine left when it was killed goes before the remux looks for what it needs to read the rip
/// again. While the job waits for `ffprobe`, or has failed for want of the rip, `mkvmerge.json` is what speaks for the
/// rip then, and not a file that does not read.
#[test]
fn a_half_header_goes_before_the_remux_looks_for_ffprobe_and_the_rip() {
    for (gone, end) in [("ffprobe", "AwaitingTool"), ("the rip", "Failed")] {
        let h = harness(&["movie-direct"], settings());
        let id = old_job_before_its_remux(&h);
        let folder = h.job_dir(&id).join(KEY);
        fs::write(folder.join("header.json"), "{ \"streams\": [").unwrap();
        let file = match gone {
            "ffprobe" => h.tools().join(exe_name(Tool::Ffprobe)),
            _ => h.staging().join(&id).join("rip").join(KEY).join("title_t00.mkv"),
        };
        fs::rename(&file, file.with_extension("aside")).unwrap();
        h.restart();
        h.wait(end, |h| h.state_of(&id) == end);
        h.settle();
        assert!(!folder.join("header.json").exists() && folder.join("mkvmerge.json").is_file(), "{gone}");
        assert!(common::remuxes_run(&h).is_empty(), "{gone}");
        fs::rename(file.with_extension("aside"), &file).unwrap();
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("retry", json!({"job": id}));
        h.wait("Filed", |h| h.state_of(&id) == "Filed");
        assert_read_again_before_the_remux(&h, &id);
    }
}

/// A cancel while an old job's rip is read, or while the copy runs, ends the job as cancelled, not with what the killed
/// run says, and it goes on after a retry. The owner of the job says so whatever the step answers, so this does not
/// show that the step looks for the cancel before it judges the error (FM-R31); what it shows of the step is that the
/// header whose read was stopped goes again, and that one which was read stays. A half header that an engine left when
/// it was killed is read again.
#[test]
fn a_cancel_before_or_in_the_remux_ends_as_cancelled() {
    for (file, needles) in [("ffprobe-files.json", ["stream_disposition", "title_t00.mkv"]),
                            ("ffmpeg-files.json", common::REMUX)] {
        let h = harness(&["movie-direct"], settings());
        common::hold_without_watchdogs(&h);
        let id = old_job_before_its_remux(&h);
        let header = h.job_dir(&id).join(KEY).join("header.json");
        fs::write(&header, "{ \"streams\": [").unwrap();
        common::change_answer(&h, file, &needles, |answer| answer["hang_after_line"] = json!(0));
        let starts = |h: &Harness| {
            let holds = |spawn: &Spawn| needles.iter().all(|needle| spawn.args.iter().any(|arg| arg.contains(needle)));
            h.spawns().iter().filter(|spawn| holds(spawn)).count()
        };
        let before = starts(&h);
        h.restart();
        h.wait("the hanging run", |h| starts(h) > before);
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("cancel", json!({"job": id}));
        h.settle();
        let record = h.record(&id);
        assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
        assert_eq!(record.message.as_deref(), Some("cancelled by the owner"), "{file}");
        assert_eq!(header.exists(), file == "ffmpeg-files.json", "{file}");
        common::change_answer(&h, file, &needles, |answer| {
            answer.as_object_mut().unwrap().remove("hang_after_line");
        });
        c.ok("retry", json!({"job": id}));
        let record = wait_for_file_end(&h, &id);
        assert_eq!(record.state, State::Filed, "{file}: {:?}", record.message);
    }
}

/// `ffprobe` reads the finished file, so nothing is copied for hours while it is missing.
#[test]
fn no_film_is_copied_without_ffprobe() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    h.run_until("Remuxing");
    let id = common::job_of(&h, DISC);
    let ffprobe = h.tools().join(exe_name(Tool::Ffprobe));
    fs::rename(&ffprobe, ffprobe.with_extension("aside")).unwrap();
    h.restart();
    h.wait("AwaitingTool", |h| h.state_of(&id) == "AwaitingTool");
    h.settle();
    let missing = |line: &Transition| line.event == Some(Event::ToolMissing { tool: Tool::Ffprobe });
    assert!(h.transitions(&id).iter().any(missing));
    assert!(common::remuxes_run(&h).is_empty());
    fs::rename(ffprobe.with_extension("aside"), &ffprobe).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
}

/// The check of `h`'s film hangs at each listing that has `needles`, until `let_go`: the job's ID.
fn hanging_in_the_check(h: &Harness, needles: [&str; 2]) -> String {
    common::hold_without_watchdogs(h);
    let answer = json!({"args_contain": needles, "stdout": "packets.csv", "hang_after_line": 1});
    common::answer_first(h, "ffprobe-files.json", answer);
    h.insert("tok0", DISC);
    let id = common::job_of(h, DISC);
    let hangs = move |spawn: &Spawn| needles.iter().all(|needle| spawn.args.iter().any(|arg| arg.contains(needle)));
    h.wait("the hanging listing", |h| h.spawns().iter().any(hangs));
    assert!(partial(h, &id).is_file() && !final_path(h).exists());
    id
}

/// The next listing that has `needles` ends.
fn let_go(h: &Harness, needles: [&str; 2]) {
    common::change_answer(h, "ffprobe-files.json", &needles, |answer| {
        answer.as_object_mut().unwrap().remove("hang_after_line");
    });
}

/// The partial file of the title `KEY`.
fn partial(h: &Harness, id: &str) -> PathBuf {
    h.library().join(".lazymkv-partial").join(format!("{id}-{KEY}.mkv.partial"))
}

/// A stop of the engine in the check leaves the partial file. The next engine does not go on with a file that was
/// checked in part: it copies the film again and checks all of it.
#[test]
fn a_restart_in_the_check_copies_again() {
    let h = harness(&["movie-direct"], settings());
    let id = hanging_in_the_check(&h, common::FILE_LISTED);
    let_go(&h, common::FILE_LISTED);
    h.restart();
    let record = wait_for_file_end(&h, &id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    assert_eq!((common::remuxes_run(&h).len(), common::pieces_listed(&h).len()), (2, 2 + 6));
    assert!(final_path(&h).is_file() && !partial(&h, &id).exists());
}

/// FM-R31: a forced stop ends the check, and the job ends as cancelled. After a retry the film is copied again.
#[test]
fn a_forced_stop_in_the_check_copies_again() {
    let h = harness(&["movie-direct"], settings());
    let id = hanging_in_the_check(&h, common::FILE_LISTED);
    h.shutdown_handle().shutdown(true);
    assert!(h.wait_for_exit(common::WAIT * ci_factor()), "the forced shutdown never ended");
    let record = h.record(&id);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
    assert_eq!(record.message.as_deref(), Some("cancelled by the owner"));
    assert!(!final_path(&h).exists());
    let_go(&h, common::FILE_LISTED);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("retry", json!({"job": id}));
    let record = wait_for_file_end(&h, &id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    assert_eq!((common::remuxes_run(&h).len(), common::pieces_listed(&h).len()), (2, 2 + 6));
}

/// FM-R31: a cancel ends the check at once, whichever file is being read. No further piece is listed, nothing is said
/// of a difference or of a read that failed, and nothing is filed.
#[test]
fn a_cancel_ends_the_check() {
    for (needles, listed) in [(common::RIP_LISTED, 1), (common::FILE_LISTED, 2)] {
        let h = harness(&["movie-direct"], settings());
        let id = hanging_in_the_check(&h, needles);
        let mut c = Client::open(&h);
        c.snapshot();
        c.ok("cancel", json!({"job": id}));
        h.settle();
        let record = h.record(&id);
        assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Remuxing) });
        assert_eq!(record.message.as_deref(), Some("cancelled by the owner"), "{needles:?}");
        assert_eq!(common::pieces_listed(&h).len(), listed, "{needles:?}");
        assert!(!final_path(&h).exists() && !h.job_dir(&id).join(KEY).join("copy-check.json").exists());
        let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
        assert!(!log.contains("differs from the rip"), "{log}");
        let_go(&h, needles);
        c.ok("retry", json!({"job": id}));
        let record = wait_for_file_end(&h, &id);
        assert_eq!(record.state, State::Filed, "{needles:?}: {:?}", record.message);
    }
}

/// FM-9, FM-R28: the first Decide, which holds its probes, reads either header too. The files are swapped when
/// `ffprobe` is started for the streams, after the header was recorded.
#[test]
fn a_first_decide_reads_mkvmerges_header_in_place_of_ffprobes() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let folder = h.job_dir(&id).join("t00-00800");
    h.on_spawn(&["-show_streams", "t00-00800"], move || common::swap_header_in(&folder));
    h.run_until("Filed");
    assert!(h.job_dir(&id).join("t00-00800/mkvmerge.json").is_file(), "the hook ran");
    assert_read_again_before_the_remux(&h, &id);
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(!log.contains("decide inputs read back"), "{log}");
}

/// FM-9: a title whose folder has lost its header is not filed, and the job's message names both files. The header is
/// removed when the remux starts, after the last reader that takes a recording's folder.
#[test]
fn a_title_folder_without_a_header_fails_naming_both_files() {
    let h = harness(&["movie-direct"], settings());
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let folder = h.job_dir(&id).join("t00-00800");
    let header = folder.join("header.json");
    h.on_spawn(&common::REMUX, move || fs::remove_file(&header).unwrap());
    h.run_until("Failed");
    let message = h.record(&id).message.expect("a failed job says why");
    let [new, old] = ["header.json", "mkvmerge.json"].map(|name| folder.join(name).display().to_string());
    assert!(message.contains(&format!("neither {new} nor {old} is there")), "{message}");
}

/// The PR #6 review's V14 (R-B1, RR1-14): a Decide after a restart reads the job's remembered.json back with dev's
/// readers and applies the same track overrides, even with the data folder's remembered decision gone: Decide never
/// reads the data folder's file. The remembered decision keeps movie-direct's one audio stream first and as the
/// default, which sets the audio part to 1.00.
#[test]
fn a_decide_after_restart_applies_the_jobs_remembered_track_overrides() {
    let h = harness(&["movie-direct"], settings());
    let fp = h.fingerprint(DISC);
    let data_copy = h.data().join("remembered").join(format!("{fp}.json"));
    fs::create_dir_all(data_copy.parent().unwrap()).unwrap();
    fs::write(&data_copy, format!(concat!(
        r#"{{"format":"lazymkv remembered v1","fingerprint":"{fp}","tmdb":{{"kind":"movie","id":900001}},"titles":[{{"#,
        r#""source_file":"00800.mpls","dvd_title":null,"segment_map":"1","seconds":7150,"role":{{"role":"feature"}},"#,
        r#""audio":[{{"signature":{{"kind":"audio","language":"eng","codec":"dts-hd-ma","channels":6,"position":0}},"#,
        r#""action":"keep","order":0,"default":true}}],"subtitles":[]}}]}}"#), fp = fp)).unwrap();
    h.insert("tok0", DISC);
    h.run_until("Decided");
    let dir = h.job_dir(&only_job(&h));
    let key = dir.join("t00-00800");
    let first = fs::read(key.join("decide.json")).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&first).unwrap();
    assert_eq!(doc["decision"]["decision"]["audio"]["confidence"], json!(1.0));
    fs::remove_file(&data_copy).unwrap();
    h.restart();
    h.run_until("Filed");
    assert!(fs::read_to_string(dir.join("job.log")).unwrap().contains(
        "decide inputs read back from the job folder with lazymkv-dev's readers (design part 5.10)"));
    assert_eq!(fs::read(key.join("decide.json")).unwrap(), first);
}

#[test]
fn awaiting_lookup_recreates_its_timer() {
    use lazymkv_engine::testkit::StepScript;
    use lazymkv_engine::StepResult;
    let steps = vec![
        ("RunScan", StepScript::Result(StepResult { event: Some(Event::ScanDone), message: None })),
        ("Plan", StepScript::Result(StepResult { event: Some(Event::PlanDone { mode: lazymkv_core::plan::Mode::Direct }), message: None })),
        ("CheckSpace", StepScript::Result(StepResult { event: Some(Event::SpaceOk), message: None })),
        ("RipTitle", StepScript::Result(StepResult { event: Some(Event::TitleRipped), message: None })),
        ("VerifyFile", StepScript::Result(StepResult { event: Some(Event::TitleVerified { last: true }), message: None })),
        ("Eject", StepScript::Result(StepResult { event: Some(Event::Ejected), message: None })),
        ("Probe", StepScript::Result(StepResult { event: Some(Event::ProbeDone), message: None })),
        ("ExtractSubtitleEvidence", StepScript::Result(StepResult { event: None, message: None })),
        ("MakeMenuMap", StepScript::Result(StepResult { event: None, message: None })),
        ("Decide", StepScript::Result(StepResult { event: Some(Event::LookupPending), message: None })),
    ];
    let h = Harness::new_scripted(steps, settings());
    h.insert("tok0", DISC);
    h.run_until("AwaitingLookup");
    let dir = h.job_dir(&only_job(&h));
    // PF-4: the scripted Eject never calls the ejector, so this stands for the removal a real eject causes (R22.6).
    h.remove("tok0");
    h.restart();
    let restart = transitions(&dir).pop().unwrap();
    assert_eq!(restart.event, Some(Event::EngineRestart { disc_present: false }));
    assert_eq!(restart.actions, vec![Action::StartTimer { minutes: 60 }]);
    let before = transitions(&dir).len();
    h.fire_timers();
    let after = std::time::Instant::now();
    // 10 s, 40 s under CI (Ruling R29.c5).
    let wait = std::time::Duration::from_secs(10) * ci_factor();
    while transitions(&dir).len() == before && after.elapsed() < wait {
        std::thread::yield_now();
    }
    let fired = transitions(&dir).pop().unwrap();
    assert!(matches!(fired.old, Some(State::AwaitingLookup { .. })));
    assert!(matches!(fired.event, Some(Event::LookupPending | Event::LookupAnswered)));
}

// ---- Unpersisted transitions (review round 1, V1, RR1-16; Ruling W23) ----

/// The ID of the first job of the base scenario's disc.
fn first_job(h: &Harness) -> String {
    format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase())
}

/// RR1-16 (engine.md:593; Ruling W23): with no Java and a profile MakeMKV rejects, RunScan posts ToolMissing { Java }
/// and the fallback's `record.profile`, then reports ScanDone. When ToolMissing's transition and the failure fed in its
/// place both cannot be persisted, the report stops there: ScanDone is not fed, so no Scanned is persisted with the
/// job profile while scan.txt came from the fallback.
#[test]
fn a_lost_tool_missing_java_stops_the_report_before_scan_done() {
    use lazymkv_core::job::Tool;
    let h = harness(&["movie-direct", "movie-direct-fallback"], json!({"keep_tuning_evidence": false,
        "drive_settle_s": 0, "drive_ready_timeout_s": 1, "tool_paths": {"java": null}}));
    h.refuse_persists(|_, transition| {
        transition.event == Some(Event::ToolMissing { tool: Tool::Java }) || matches!(transition.new, State::Failed { .. })
    });
    h.insert("tok0", DISC);
    let id = first_job(&h);
    let kept = format!("{id}: keeps its persisted state Fingerprinted until a restart resumes it");
    h.wait("the lost ToolMissing's failure kept", |h| h.engine_log().contains(&kept));
    h.settle();
    let lines = h.transitions(&id);
    assert!(lines.iter().all(|line| line.event != Some(Event::ScanDone)), "ScanDone was fed: {lines:?}");
    let record = h.record(&id);
    assert_eq!(record.state, State::Fingerprinted);
    assert_eq!(record.profile, "job.mmcp.xml");
    assert!(h.job_dir(&id).join("fallback.mmcp.xml").is_file(), "the fallback scan ran");
}

/// V1 (engine.md:592; Ruling W23): CheckSpace's SpaceOk in Planned, a state with no failure row, whose transition
/// cannot be persisted is kept and fed again at a one-minute timer, again after each refusal, until it persists; the
/// job then rips and files as usual.
#[test]
fn a_planned_job_whose_next_transition_failed_to_persist_moves_on_at_the_retry_timer() {
    let h = harness(&["movie-direct"], settings());
    h.refuse_persists(|_, transition| transition.event == Some(Event::SpaceOk));
    h.insert("tok0", DISC);
    let id = first_job(&h);
    let kept = format!("{id}: keeps its persisted state Planned; SpaceOk is fed again in 1 minute");
    h.wait("SpaceOk kept", |h| h.engine_log().contains(&kept));
    assert_eq!(h.state_of(&id), "Planned");
    assert_eq!(h.timers().pending(), vec![1]);
    h.fire_timers();
    h.wait("SpaceOk kept again", |h| h.engine_log().matches(&kept).count() == 2);
    assert_eq!(h.state_of(&id), "Planned");
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.fire_timers();
    h.wait("SpaceOk persisted", |h| h.transitions(&id).iter().any(|line| line.event == Some(Event::SpaceOk)));
    let fed = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::SpaceOk)).unwrap();
    let planned = State::Planned { mode: lazymkv_core::plan::Mode::Direct };
    assert_eq!((fed.old, fed.new), (Some(planned), State::Ripping));
    h.run_until("Filed");
}

/// V1 (engine.md:592; Ruling W23): Eject's Ejected in RipVerified, a state with no failure row, whose transition cannot
/// be persisted is kept and fed again at the one-minute timer; the disc is not ejected a second time.
#[test]
fn a_rip_verified_job_moves_on_at_the_retry_timer() {
    let h = harness(&["movie-direct"], settings());
    h.refuse_persists(|_, transition| transition.event == Some(Event::Ejected));
    h.insert("tok0", DISC);
    let id = first_job(&h);
    let kept = format!("{id}: keeps its persisted state RipVerified; Ejected is fed again in 1 minute");
    h.wait("Ejected kept", |h| h.engine_log().contains(&kept));
    assert_eq!(h.state_of(&id), "RipVerified");
    assert_eq!(h.timers().pending(), vec![1]);
    assert_eq!(h.ejector().calls(), vec!["tok0".to_string()]);
    h.allow_persists();
    h.fire_timers();
    h.run_until("Filed");
    let fed = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::Ejected)).unwrap();
    assert_eq!((fed.old, fed.new), (Some(State::RipVerified { after_copy: false }), State::Ejected { after_copy: false }));
    assert_eq!(h.ejector().calls(), vec!["tok0".to_string()]);
}

/// V1 (engine.md:592; Ruling W23): an Ejected job's FilePhaseSlot whose transition cannot be persisted goes back into
/// the slot's queue (review round 1) and is granted again at the one-minute timer, with no other job's transition,
/// lookup round, `settings_set` or restart needed.
#[test]
fn an_ejected_jobs_slot_grant_is_persisted_at_the_retry_timer() {
    let h = harness(&["movie-direct"], settings());
    h.refuse_persists(|_, transition| transition.event == Some(Event::FilePhaseSlot));
    h.insert("tok0", DISC);
    let id = first_job(&h);
    let kept = format!("{id}: keeps its persisted state Ejected; FilePhaseSlot is fed again in 1 minute");
    h.wait("FilePhaseSlot kept", |h| h.engine_log().contains(&kept));
    h.settle();
    assert_eq!(h.state_of(&id), "Ejected");
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.fire_timers();
    h.run_until("Filed");
    let granted = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::FilePhaseSlot)).unwrap();
    assert_eq!((granted.old, granted.new), (Some(State::Ejected { after_copy: false }), State::Inspecting));
}

/// Ruling T3-20-a: a refeed timer sends its own message. A's FilePhaseSlot is refused and kept with a refeed timer,
/// then B's Ejected grants A the slot, which takes A's entry out while that timer is still pending; A then reaches
/// AwaitingLookup with its hourly timer. The refeed timer running out finds no entry and does nothing: no lookup round
/// starts, so no transition follows, and only the hourly timer stays pending, one chain as spec 10.1 retries hourly.
#[test]
fn a_refeed_timer_whose_entry_a_later_grant_took_out_starts_no_lookup_round() {
    use lazymkv_engine::testkit::StepScript;
    use lazymkv_engine::StepResult;
    fn ok(event: Event) -> StepScript {
        StepScript::Result(StepResult { event: Some(event), message: None })
    }
    let disc_phase = || {
        vec![
            ("RunScan", ok(Event::ScanDone)),
            ("Plan", ok(Event::PlanDone { mode: lazymkv_core::plan::Mode::Direct })),
            ("CheckSpace", ok(Event::SpaceOk)),
            ("RipTitle", ok(Event::TitleRipped)),
            ("VerifyFile", ok(Event::TitleVerified { last: true })),
            ("Eject", ok(Event::Ejected)),
        ]
    };
    let mut steps = disc_phase(); // A's disc phase
    steps.extend(disc_phase()); // B's disc phase
    steps.extend([("Probe", ok(Event::ProbeDone)), ("Decide", ok(Event::LookupPending))]); // A's file phase
    let h = Harness::new_scripted(steps, settings());
    h.refuse_persists(|_, transition| transition.event == Some(Event::FilePhaseSlot));
    h.insert("tok0", DISC);
    let a = first_job(&h);
    let kept = format!("{a}: keeps its persisted state Ejected; FilePhaseSlot is fed again in 1 minute");
    h.wait("A's FilePhaseSlot kept", |h| h.engine_log().contains(&kept));
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.insert("tok1", "disc-b");
    h.wait("A in AwaitingLookup", |h| h.state_of(&a) == "AwaitingLookup");
    h.settle();
    assert_eq!(h.timers().pending(), vec![1, 60], "the refeed timer outlives A's entry");
    let before = h.transitions(&a).len();
    h.timers().fire_lasting(1);
    h.settle();
    let lines = h.transitions(&a);
    assert_eq!(lines.len(), before, "a lookup round ran: {:?}", lines.last());
    assert_eq!(h.timers().pending(), vec![60]);
    assert_eq!(h.state_of(&a), "AwaitingLookup");
}

/// Ruling T3-20-b: a lookup round's end takes an Ejected job with a lookup still pending out of the slot's queue and
/// feeds LookupPending. When that transition cannot be persisted, the event is kept with its waiting message and fed
/// again at the one-minute refeed timer, so the job reaches AwaitingLookup; its hourly timer's round answers, and the
/// job files.
#[test]
fn an_ejected_jobs_refused_lookup_pending_is_kept_and_fed_again_at_the_retry_timer() {
    let h = harness(&["movie-direct", "movie-direct-lookup-later"], settings());
    h.scan_waits_for_lookups(false);
    h.refuse_persists(|_, transition| transition.event == Some(Event::LookupPending));
    h.insert("tok0", DISC);
    let id = first_job(&h);
    let kept = format!("{id}: keeps its persisted state Ejected; LookupPending is fed again in 1 minute");
    h.wait("LookupPending kept", |h| h.engine_log().contains(&kept));
    h.settle();
    assert_eq!(h.state_of(&id), "Ejected");
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.fire_timers();
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    // state.json is replaced before the transitions line is appended (store.rs), so the line gets its own wait.
    h.wait("the LookupPending line", |h| h.transitions(&id).iter().any(|line| line.event == Some(Event::LookupPending)));
    let fed = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::LookupPending)).unwrap();
    assert_eq!(fed.old, Some(State::Ejected { after_copy: false }));
    assert!(h.record(&id).message.is_some(), "the waiting message is fed again with the kept event");
    h.fire_timers();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
}

/// Review round 1 of pull request 3 (R27): an AwaitingLookup job's hourly round that finds the lookup still pending
/// feeds LookupPending; when that transition cannot be persisted, the event is kept and fed again at the one-minute
/// refeed timer, which restarts the hourly timer. Before the fix the event was lost and the hourly chain ended.
#[test]
fn an_awaiting_lookup_jobs_refused_lookup_pending_is_kept_and_its_hourly_timer_restarts() {
    let h = harness(&["movie-direct", "movie-direct-lookup-down"], settings());
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC);
    let id = first_job(&h);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.settle();
    h.refuse_persists(|_, transition| {
        transition.event == Some(Event::LookupPending) && matches!(transition.old, Some(State::AwaitingLookup { .. }))
    });
    h.fire_timers();
    let kept = format!("{id}: keeps its persisted state AwaitingLookup; LookupPending is fed again in 1 minute");
    h.wait("LookupPending kept", |h| h.engine_log().contains(&kept));
    h.settle();
    assert_eq!(h.timers().pending(), vec![1]);
    let before = h.transitions(&id).len();
    h.allow_persists();
    h.fire_timers();
    h.wait("LookupPending persisted", |h| h.transitions(&id).len() > before);
    let fed = h.transitions(&id).pop().unwrap();
    assert_eq!(fed.event, Some(Event::LookupPending));
    assert!(matches!(fed.old, Some(State::AwaitingLookup { .. })), "{:?}", fed.old);
    assert!(matches!(fed.new, State::AwaitingLookup { .. }), "{:?}", fed.new);
    assert_eq!(fed.actions, vec![Action::StartTimer { minutes: 60 }]);
    h.settle();
    assert_eq!(h.timers().pending(), vec![60]);
}

/// Review round 1 of pull request 3 (R27): an AwaitingLookup job's LookupAnswered whose transition cannot be persisted
/// is kept and fed again at the one-minute refeed timer, and the job files.
#[test]
fn an_awaiting_lookup_jobs_refused_lookup_answered_is_kept_and_the_job_files() {
    let h = harness(&["movie-direct", "movie-direct-lookup-later"], settings());
    h.scan_waits_for_lookups(false);
    h.insert("tok0", DISC);
    let id = first_job(&h);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.settle();
    h.refuse_persists(|_, transition| transition.event == Some(Event::LookupAnswered));
    h.fire_timers();
    let kept = format!("{id}: keeps its persisted state AwaitingLookup; LookupAnswered is fed again in 1 minute");
    h.wait("LookupAnswered kept", |h| h.engine_log().contains(&kept));
    h.settle();
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.fire_timers();
    h.wait("Filed", |h| h.state_of(&id) == "Filed");
    let answered = h.transitions(&id).into_iter().find(|line| line.event == Some(Event::LookupAnswered)).unwrap();
    assert_eq!(answered.actions, vec![Action::RefreshIdentity, Action::Notify { event: NotifyEvent::Resumed }]);
}

/// Review round 1 of pull request 3 (R27): a restart whose EngineRestart cannot be persisted for an AwaitingLookup job
/// keeps the event and feeds it again at the one-minute refeed timer, which starts the hourly timer the lost
/// transition would have started.
#[test]
fn a_refused_engine_restart_in_awaiting_lookup_is_kept_and_starts_the_hourly_timer() {
    use lazymkv_engine::testkit::StepScript;
    use lazymkv_engine::StepResult;
    fn ok(event: Event) -> StepScript {
        StepScript::Result(StepResult { event: Some(event), message: None })
    }
    let steps = vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", ok(Event::PlanDone { mode: lazymkv_core::plan::Mode::Direct })),
        ("CheckSpace", ok(Event::SpaceOk)),
        ("RipTitle", ok(Event::TitleRipped)),
        ("VerifyFile", ok(Event::TitleVerified { last: true })),
        ("Eject", ok(Event::Ejected)),
        ("Probe", ok(Event::ProbeDone)),
        ("ExtractSubtitleEvidence", StepScript::Result(StepResult { event: None, message: None })),
        ("MakeMenuMap", StepScript::Result(StepResult { event: None, message: None })),
        ("Decide", ok(Event::LookupPending)),
    ];
    let h = Harness::new_scripted(steps, settings());
    h.insert("tok0", DISC);
    h.run_until("AwaitingLookup");
    let id = only_job(&h);
    // PF-4: the scripted Eject never calls the ejector, so this stands for the removal a real eject causes (R22.6).
    h.remove("tok0");
    h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::EngineRestart { .. })));
    h.restart();
    let kept = format!("{id}: keeps its persisted state AwaitingLookup; EngineRestart is fed again in 1 minute");
    h.wait("EngineRestart kept", |h| h.engine_log().contains(&kept));
    h.settle();
    assert_eq!(h.timers().pending(), vec![1]);
    h.allow_persists();
    h.fire_timers();
    h.wait("EngineRestart persisted", |h| {
        h.transitions(&id).iter().any(|line| matches!(line.event, Some(Event::EngineRestart { .. })))
    });
    let restarted = h.transitions(&id).pop().unwrap();
    assert_eq!(restarted.event, Some(Event::EngineRestart { disc_present: false }));
    assert_eq!(restarted.actions, vec![Action::StartTimer { minutes: 60 }]);
    h.settle();
    assert_eq!(h.timers().pending(), vec![60]);
}

#[test]
fn a_restart_reads_a_stale_copy_as_pending_and_asks_nothing() {
    let h = harness(&[DISC, "movie-direct-probe-error"], settings()); // Failed: no step runs at the restart
    h.insert("tok0", DISC);
    h.run_until("Failed");
    let id = only_job(&h);
    stale(&h, &id, "tmdb-record.json");
    let before = h.http().requests().len();
    h.restart();
    h.settle();
    assert_eq!(h.http().requests().len(), before, "the engine's start sends no request (design part 4.4)");
    let log = h.engine_log();
    assert!(log.contains(&format!("{id}: tmdb-record.json is more than six months old or was deleted, and is fetched again")), "{log}");
    assert!(!log.contains("test-token"));
}

fn tuning_on() -> serde_json::Value {
    json!({"keep_tuning_evidence": true, "drive_settle_s": 0, "drive_ready_timeout_s": 1})
}

/// The job's ID, with `tmdb-record.json` made stale just before the job's first Probe, so the unit's Decide asks TMDb
/// for it again.
fn stale_before_the_probe(h: &Harness) -> String {
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let path = h.job_dir(&id).join("tmdb-record.json");
    h.on_spawn(&["-show_streams"], move || {
        let mut copy: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        copy["fetched_at"] = json!("2026-01-01");
        fs::write(&path, serde_json::to_vec_pretty(&copy).unwrap()).unwrap();
    });
    id
}

/// The spawns of steps 10 and 10a (the worker, and ffmpeg where it copies the subtitles out or reads the sound, so not
/// its `-version` and not the copy of the finished file), over the harness's whole life: its spawn list spans a
/// restart.
fn unit_spawns(h: &Harness) -> Vec<String> {
    h.spawns()
        .into_iter()
        .filter_map(|s| {
            let stem = s.program.file_stem()?.to_str()?.to_string();
            let unit = match stem.as_str() {
                "lazymkv-ocr" => true,
                "ffmpeg" => !s.args.iter().any(|a| a == "-version" || a.ends_with(".partial")),
                _ => false,
            };
            unit.then(|| format!("{stem} {}", s.args.join(" ")))
        })
        .collect()
}

fn workers(spawns: &[String]) -> usize {
    spawns.iter().filter(|s| s.starts_with("lazymkv-ocr ")).count()
}

/// The reason LookupAnswered's new identity adds to decide.json (design part 8.1, `movie-direct`'s TMDb answer): a
/// re-run after the round has it, a run with no failed refetch does not, so `decided` leaves it out.
const REFRESHED: &str = "the identity was made again with the answered lookups (8.1): step tmdb_one, confidence 0.90";

/// `doc` without its `REFRESHED` line, the comma before it taken away when that line was an array's last.
fn without_refreshed(doc: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in doc.lines() {
        if !line.contains(REFRESHED) {
            lines.push(line.to_string());
        } else if !line.ends_with(',') {
            if let Some(last) = lines.last_mut().filter(|last| last.ends_with(',')) {
                last.pop();
            }
        }
    }
    lines.join("\n")
}

/// decide.json, the title's decision and the `subtitle_text_unread` notes once the job's DecisionDone is persisted,
/// without the harness's own folder (`common::masked`) and decide.json without `REFRESHED`.
fn decided(h: &Harness, id: &str) -> String {
    h.wait("DecisionDone", |h| {
        h.transitions(id).iter().any(|l| matches!(l.event, Some(Event::DecisionDone { .. })))
    });
    let record = h.record(id);
    let unread: Vec<_> = record
        .notes
        .iter()
        .filter(|n| serde_json::to_value(&n.note).unwrap() == json!("subtitle_text_unread"))
        .collect();
    let text = [
        without_refreshed(&fs::read_to_string(h.job_dir(id).join(KEY).join("decide.json")).unwrap()),
        serde_json::to_string(&record.titles[0].decision).unwrap(),
        serde_json::to_string(&unread).unwrap(),
    ]
    .join("\n");
    common::masked(h, &text)
}

/// The decision of `scenarios` run straight through, with no failed refetch and no restart.
fn straight(scenarios: &[&str]) -> String {
    let h = harness(scenarios, tuning_on());
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    h.insert("tok0", DISC);
    decided(&h, &id)
}

/// `scenarios` with the late lookup: the unit runs, Decide waits in AwaitingLookup, the engine restarts there.
fn restarted_in_awaiting_lookup(scenarios: &[&str]) -> (Harness, String) {
    let mut all = scenarios.to_vec();
    all.push("movie-direct-two-subs-lookup-late");
    let h = harness(&all, tuning_on());
    let id = stale_before_the_probe(&h);
    h.insert("tok0", DISC);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.restart();
    (h, id)
}

#[test]
fn a_restart_with_a_complete_staged_folder_skips_steps_10_and_10a() {
    for scenarios in [&[DISC, "movie-direct-two-subs"][..], &[DISC, "movie-direct-two-subs", "movie-direct-two-subs-panic"][..]] {
        let expected = straight(scenarios);
        let (h, id) = restarted_in_awaiting_lookup(scenarios);
        let first = unit_spawns(&h);
        assert_eq!(workers(&first), 2, "{scenarios:?}: {first:?}");
        h.fire_timers();
        let got = decided(&h, &id);
        assert_eq!(unit_spawns(&h), first, "{scenarios:?}: steps 10 and 10a ran again after the restart");
        let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
        assert!(log.contains("t00-00800: steps 10 and 10a skipped: the staged tuning folder is complete"), "{log}");
        assert_eq!(got, expected, "{scenarios:?}");
        // A reading that lost a stream says nothing of how long one takes. The second engine runs none of it again.
        let reading = if scenarios.len() == 2 { "reading t00-00800 4: measured" } else { "reading t00-00800 4: done" };
        let first = [
            "rip t00-00800 4096: t00-00800/rip.txt",
            "rip t00-00800 4096: measured",
            "subtitles t00-00800 4096: t00-00800/evidence-ffmpeg.txt",
            "subtitles t00-00800 4096: measured",
            "reading t00-00800 4: lazymkv-ocr s0",
            reading,
            "levels t00-00800 4096: t00-00800/pass.txt",
            "levels t00-00800 4096: measured",
        ];
        let ends = &common::TITLE_MEASURED;
        assert_eq!(common::news_of(&h, &id), [&first[..], ends, ends].concat(), "{scenarios:?}");
    }
}

/// Review Focus 3: the engine stopped while it moved stream 1's output into the staged subs-ocr folder, after stream
/// 0's had landed. The unit persists no transition between its moves, so the test leaves the folder as that stop does.
#[test]
fn a_restart_after_a_torn_move_deletes_the_staged_folder_and_reads_again() {
    let expected = straight(&[DISC, "movie-direct-two-subs"]);
    let (h, id) = restarted_in_awaiting_lookup(&[DISC, "movie-direct-two-subs"]);
    let subs = h.staging().join(&id).join("tuning").join(KEY).join("subs-ocr");
    for file in ["summary.json", "sub-1.ocr.jsonl", "sub-1.run.json"] {
        fs::remove_file(subs.join(file)).unwrap();
    }
    fs::remove_dir_all(subs.join("s1")).unwrap();
    assert!(subs.join("sub-0.ocr.jsonl").is_file());
    let first = unit_spawns(&h);
    // The stand-in worker answers its runs in turn (stream 0's files, then stream 1's for every later run), so its
    // count starts again for the second unit's two streams.
    fs::remove_file(h.tools().join("lazymkv-ocr.calls.json")).unwrap();
    h.fire_timers();
    let got = decided(&h, &id);
    assert_eq!(workers(&unit_spawns(&h)), workers(&first) + 2, "both streams are read again");
    for file in ["summary.json", "sub-0.ocr.jsonl", "sub-1.ocr.jsonl"] {
        assert!(subs.join(file).is_file(), "{file}");
    }
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert!(log.contains(
        "t00-00800: the staged tuning folder was incomplete, so it was deleted and steps 10 and 10a run again"), "{log}");
    assert_eq!(got, expected);
}

/// FM-12: a job whose subtitles `mkvmerge` copied out, so that their record is `evidence-mkvmerge.txt`, goes on after
/// the update. With its staged folder complete nothing runs again; else `ffmpeg` copies the subtitles and writes its
/// own record beside the old one.
#[test]
fn a_restart_goes_on_with_a_job_whose_subtitles_mkvmerge_copied_out() {
    let expected = straight(&[DISC, "movie-direct-two-subs"]);
    for complete in [true, false] {
        let (h, id) = restarted_in_awaiting_lookup(&[DISC, "movie-direct-two-subs"]);
        let folder = h.job_dir(&id).join(KEY);
        let names = fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let records: Vec<String> = names.filter(|name| name.starts_with("evidence-ffmpeg.txt")).collect();
        for record in &records {
            fs::rename(folder.join(record), folder.join(record.replacen("ffmpeg", "mkvmerge", 1))).unwrap();
        }
        if !complete {
            let read = h.staging().join(&id).join("tuning").join(KEY).join("subs-ocr");
            fs::remove_file(read.join("summary.json")).unwrap();
            // The stand-in worker answers its runs in turn, so its count starts again for the two streams.
            fs::remove_file(h.tools().join("lazymkv-ocr.calls.json")).unwrap();
        }
        let first = unit_spawns(&h).len();
        h.fire_timers();
        assert_eq!(decided(&h, &id), expected, "complete: {complete}");
        assert_eq!(unit_spawns(&h).len() == first, complete);
        assert!(folder.join("evidence-mkvmerge.txt").is_file(), "complete: {complete}");
        assert_eq!(folder.join("evidence-ffmpeg.txt").is_file(), !complete);
    }
}

/// Design part 5.10, T5-R51: a held two-stream job with one stream unread, approved after a restart, decides from the
/// staged text and summary.json's unread stream with dev's readers, exactly as `lazymkvctl decide` does over the same
/// folders.
#[test]
fn a_held_job_approved_after_a_restart_reads_the_staged_text_and_the_unread_streams() {
    let h = harness(&["movie-direct", "movie-direct-two-subs", "movie-direct-two-subs-panic"], settings());
    fs::create_dir_all(final_path(&h).parent().unwrap()).unwrap();
    fs::write(final_path(&h), b"owner's").unwrap();
    h.insert("tok0", DISC);
    h.run_until("NeedsReview");
    let id = only_job(&h);
    let dir = h.job_dir(&id);
    h.restart();
    fs::remove_file(final_path(&h)).unwrap();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    let decisions = |h: &Harness| {
        transitions(&h.job_dir(&id)).iter().filter(|line| matches!(line.event, Some(Event::DecisionDone { .. }))).count()
    };
    h.wait("the decision made again", |h| decisions(h) == 2);
    assert!(fs::read_to_string(dir.join("job.log")).unwrap().contains(
        "decide inputs read back from the job folder with lazymkv-dev's readers (design part 5.10)"));
    let staged = h.staging().join(&id).join("tuning").join(KEY).join("subs-ocr");
    let ctx = Ctx::for_test(h.data());
    let (rec, label) = rec_folder(&ctx, &dir.join(KEY).display().to_string()).unwrap_or_else(|r| panic!("{}", r.line));
    let options = PlanOptions {
        settings: Some(dir.join("settings.json")),
        tmdb_search: Some(dir.join("tmdb-search.json")),
        tmdb_record: Some(dir.join("tmdb-record.json")),
        remembered: None,
        overrides: None,
        again: None,
        sessions: None,
        planned: None,
    };
    let read = read_decide_inputs(&ctx, &rec, &label, Some(&staged), None, &options).unwrap_or_else(|r| panic!("{}", r.line));
    assert_eq!(read.file.unread, Ok(vec![(1, "lazymkv-ocr exited with code 101".to_string())]));
    let mut written: serde_json::Value = serde_json::from_slice(&fs::read(dir.join(KEY).join("decide.json")).unwrap()).unwrap();
    assert_eq!(written["subtitles"],
               json!({"skipped": "stream s1 eng: not read by the engine: lazymkv-ocr exited with code 101"}));
    let object = written.as_object_mut().unwrap();
    object.remove("audio_rule_version");
    object.remove("lazymkv_version");
    assert_eq!(
        dumps(&written, Style::INDENT1_ASCII),
        dumps(&serde_json::to_value(decide_doc(&read)).unwrap(), Style::INDENT1_ASCII)
    );
}

/// Task 15's review round 1 (T5-R56): a held two-stream job approved while the staging share is unreachable waits for
/// the share instead of deciding without its text; the staged folder is moved aside to stand for the share being gone,
/// since the fake connector only answers `reach`.
#[test]
fn a_held_job_approved_while_the_staging_share_is_unreachable_waits_for_the_share() {
    let h = harness(&["movie-direct", "movie-direct-two-subs"], settings());
    fs::create_dir_all(final_path(&h).parent().unwrap()).unwrap();
    fs::write(final_path(&h), b"owner's").unwrap();
    h.insert("tok0", DISC);
    h.run_until("NeedsReview");
    let id = only_job(&h);
    let dir = h.job_dir(&id);
    assert!(dir.join(KEY).join("subs-ocr").join("summary.json").is_file(), "step 10 ran for the title");
    h.restart();
    fs::remove_file(final_path(&h)).unwrap();
    let staged = h.staging().join(&id).join("tuning").join(KEY).join("subs-ocr");
    fs::rename(&staged, staged.with_file_name("subs-ocr.away")).unwrap();
    let staging = h.staging().to_str().unwrap().to_string();
    h.shares().set_reach(&staging, Reach::Unreachable("cable out".into()));
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    h.wait("AwaitingShare", |h| h.state_of(&id) == "AwaitingShare");
    let record = h.record(&id);
    assert!(matches!(record.state, State::AwaitingShare { .. }), "{:?}", record.state);
    let message = record.message.unwrap();
    assert!(message.starts_with(&format!("{}: ", staged.display())), "{message}");
    let decisions = transitions(&dir).iter().filter(|line| matches!(line.event, Some(Event::DecisionDone { .. }))).count();
    assert_eq!(decisions, 1, "the decision was not made again without the text");
}

/// Review Focus 3, T5-R4: what a crashed run left in the work folder is deleted when the engine starts.
#[test]
fn engine_start_removes_a_leftover_work_folder() {
    let h = harness(&["movie-direct"], settings());
    let leftover = h.data().join("work").join(format!("ocr-x-{KEY}")).join("s0");
    fs::create_dir_all(&leftover).unwrap();
    fs::write(leftover.join("sub-0.ocr.jsonl"), b"{\"pts\":1.0,\"size\":900}\n").unwrap();
    h.restart();
    assert!(!h.data().join("work").exists());
    assert!(!h.engine_log().contains("could not be removed"), "{}", h.engine_log());
}

/// Changes settings.json, puts a film into `<data>/work/films` and starts the engine again. Gives the film's path and
/// the lines of engine.log about the work folder, each without its time.
fn started_with_films_in_the_work_folder(h: &Harness, change: impl FnOnce(&Path)) -> (PathBuf, Vec<String>) {
    let films = h.data().join("work").join("films");
    fs::create_dir_all(&films).unwrap();
    fs::write(films.join("film.mkv"), "a film").unwrap();
    change(&h.data().join("settings.json"));
    h.restart();
    let log = h.engine_log();
    let lines = log.lines().filter(|line| line.contains(" the work folder "));
    (films.join("film.mkv"), lines.map(|line| line.split_once(' ').unwrap().1.to_string()).collect())
}

/// `lazymkvctl setup undo` leaves such a folder and says so, and the start after a new installation must not delete it.
/// The settings refuse one today, so it comes from older ones or from a file that was changed by hand.
#[test]
fn a_folder_of_the_settings_in_the_work_folder_stays_at_the_start() {
    let all = serde_json::to_value(Settings::default()).unwrap();
    let keys = all.as_object().unwrap().keys().filter(|key| key.ends_with("_root"));
    for (at, key) in keys.enumerate() {
        let h = harness(&["movie-direct"], settings());
        let work = h.data().join("work");
        // The work folder itself, or one in it.
        let root = (if at % 2 == 0 { work.clone() } else { work.join("films") }).display().to_string();
        let (film, lines) = started_with_films_in_the_work_folder(&h, |file| {
            let mut settings: serde_json::Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
            settings[key] = json!(root);
            fs::write(file, settings.to_string()).unwrap();
        });
        assert!(film.is_file(), "{key}");
        let said = format!("the work folder {} stays, because {key} {root} lies in it", work.display());
        assert_eq!(lines, [said], "{key}");
    }
}

/// Such a path does not say where the folder is, so it can be in the work folder. `setup undo` keeps everything then.
#[test]
fn the_work_folder_stays_while_a_folder_of_the_settings_is_no_whole_path() {
    let roots: &[&str] = if cfg!(windows) { &["films", "/lazymkv/work/films", r"C:films"] } else { &["films"] };
    for root in roots {
        let h = harness(&["movie-direct"], settings());
        let (film, lines) = started_with_films_in_the_work_folder(&h, |file| {
            let mut settings: serde_json::Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
            settings["movies_root"] = json!(root);
            fs::write(file, settings.to_string()).unwrap();
        });
        assert!(film.is_file(), "{root}");
        let work = h.data().join("work");
        let said = format!("the work folder {} stays, because movies_root {root} is no whole path", work.display());
        assert_eq!(lines, [said], "{root}");
    }
}

#[test]
fn the_work_folder_stays_while_the_settings_cannot_be_read() {
    let h = harness(&["movie-direct"], settings());
    let work = h.data().join("work");
    let (film, lines) = started_with_films_in_the_work_folder(&h, |file| fs::write(file, "{").unwrap());
    assert!(film.is_file());
    let said = format!("the work folder {} stays, because the settings could not be read", work.display());
    assert_eq!(lines, [said]);
    // Nothing is said where there is none.
    fs::remove_dir_all(&work).unwrap();
    let before = h.engine_log().len();
    h.restart();
    assert!(!h.engine_log()[before..].contains(" the work folder "), "{}", h.engine_log());
}

/// Review Focus 3, design part 10.7: a forced stop during a worker run kills the worker and leaves no work folder. The
/// cap is 60 s here, so an engine that ends within 30 s killed it; the bound proves the kill and is not scaled.
#[test]
fn a_stop_during_a_worker_run_kills_it_and_leaves_no_work_folder() {
    let h = harness(&["movie-direct", "movie-direct-two-subs", "movie-direct-two-subs-cap"], settings());
    h.insert("tok0", DISC);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let work = h.data().join("work").join(format!("ocr-{id}-{KEY}"));
    let first = work.join("s0").join("sub-0.ocr.jsonl");
    h.wait("the worker's first records", |_| first.is_file());
    h.shutdown_handle().shutdown(true);
    assert!(h.wait_for_exit(Duration::from_secs(30)), "the engine did not stop within 30 s");
    assert!(!work.exists());
}

// ---- Fix-after (phase 3 design, part 7; rulings T33-R4, T33-R5, T33-R15) ----

/// The bytes of the stand-in remux's file at a re-filing: another size than the first filing's 16 bytes, so a test
/// can tell the two files apart by their bytes and by the size the record holds.
const NEW: &[u8] = b"lazymkv-refiled-file";

/// movie-direct with two English subtitle streams, filed with both (`common::filed_with_both_subtitles`), and the
/// engine restarted, so the stop hook has seen no state yet: the job's ID.
fn filed_two_subs() -> (Harness, String) {
    let h = harness(&["movie-direct", "movie-direct-two-subs"], settings());
    let id = common::filed_with_both_subtitles(&h);
    h.restart();
    (h, id)
}

/// The job's partial file of the title.
fn partial_of(h: &Harness, id: &str) -> PathBuf {
    h.library().join(".lazymkv-partial").join(format!("{id}-{KEY}.mkv.partial"))
}

/// Sends `refinalise` for the filed job `id`, with an answer that drops its first kept subtitle stream built from the
/// engine's document and the stand-in remux set to keep one subtitle track and write `NEW`, and stops the engine at
/// the re-filing's first transition into `state` (`run_until`, on a scoped thread).
fn refile_until(h: &Harness, id: &str, state: &str) {
    let mut c = Client::open(h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let overrides = common::dropping_the_first_kept(h, id, &doc);
    common::file_with_one_subtitle(h, id);
    fs::write(h.tools().join("placeholder.mkv"), NEW).unwrap();
    std::thread::scope(|scope| {
        let stop = scope.spawn(|| h.run_until(state));
        // `run_until` arms its hook as soon as its thread runs, and the re-filing reaches `state` only after its rip
        // check, a Decide, a space check and a remux by a stand-in process, so this pause only lets that thread start.
        std::thread::sleep(Duration::from_millis(50));
        c.ok("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
        stop.join().unwrap();
    });
    let record = state_json(&h.job_dir(id));
    assert_eq!(record.state.as_str(), state, "{:?}", record.message);
}

/// Review Focus 4: an engine stopped in Remuxing during a re-filing, with a half-written partial file, deletes that
/// partial when it starts again, remuxes and replaces the job's file; the library held the old file until then.
#[test]
fn a_restart_during_a_refiling_remux_finishes_it() {
    let (h, id) = filed_two_subs();
    let target = final_path(&h);
    let old = fs::read(&target).unwrap();
    refile_until(&h, &id, "Remuxing");
    assert_eq!(fs::read(&target).unwrap(), old);
    let partial = partial_of(&h, &id);
    fs::write(&partial, b"half-written").unwrap();
    // What the restarted remux finds as it starts: whether the partial file is there, and the library file's bytes.
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    let (found, at, library) = (std::sync::Arc::clone(&seen), partial.clone(), target.clone());
    h.on_spawn(&common::REMUX, move || {
        *found.lock().unwrap() = Some((at.exists(), fs::read(&library).unwrap()));
    });
    h.restart();
    let record = wait_for_file_end(&h, &id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    assert_eq!(*seen.lock().unwrap(), Some((false, old)), "the partial was deleted and the library held the old file");
    let lines = transitions(&h.job_dir(&id));
    let restarted = lines.iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. }))).unwrap();
    assert_eq!(restarted.old, Some(State::Remuxing));
    assert_eq!(restarted.actions, vec![Action::DeletePartialFile, Action::Remux]);
    assert_eq!(fs::read(&target).unwrap(), NEW);
    assert!(!partial.exists());
    let files: Vec<PathBuf> = fs::read_dir(target.parent().unwrap()).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files, vec![target.clone()]);
    let own = record.titles[0].in_library.clone().unwrap();
    assert_eq!((PathBuf::from(own.path), own.size), (target, NEW.len() as u64));
}

/// Review Focus 4: an engine stopped in Verified during a re-filing, after its replacing rename but before File was
/// recorded, as the test leaves it by moving the partial file over the library file itself. The restarted File finds
/// the partial gone and the verified size at the path, records the file, and `in_library` is the new file.
#[test]
fn a_restart_after_the_replace_takes_the_rename_as_done() {
    let (h, id) = filed_two_subs();
    let target = final_path(&h);
    refile_until(&h, &id, "Verified");
    let partial = partial_of(&h, &id);
    assert_eq!(fs::read(&partial).unwrap(), NEW);
    fs::rename(&partial, &target).unwrap();
    h.restart();
    let record = wait_for_file_end(&h, &id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    h.settle();
    let lines = transitions(&h.job_dir(&id));
    let n = lines.len();
    assert_eq!(lines[n - 2].event, Some(Event::EngineRestart { disc_present: false }));
    assert_eq!(lines[n - 2].old, Some(State::Verified));
    assert_eq!(lines[n - 1].event, Some(Event::FileDone));
    let shown = record.titles[0].filed.as_ref().unwrap().path.clone();
    let line = format!("{KEY}: the partial file is gone and {shown} holds the verified file");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    assert_eq!(log.lines().filter(|l| *l == line).count(), 1, "{log}");
    assert_eq!(fs::read(&target).unwrap(), NEW);
    let own = record.titles[0].in_library.clone().unwrap();
    let modified = fs::metadata(&target).unwrap().modified().unwrap();
    let mtime_unix = modified.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert_eq!((PathBuf::from(own.path), own.size, own.mtime_unix), (target, NEW.len() as u64, mtime_unix));
}

/// Ruling T33-R15: the engine restarts while a re-filing's rip check waits for the staging share; the re-filing is
/// lost, so the job stays Filed with its file untouched, and nothing of the answer was saved.
#[test]
fn a_restart_while_a_refiling_waits_for_its_check_leaves_the_job_filed() {
    let (h, id) = filed_two_subs();
    let target = final_path(&h);
    let dir = h.job_dir(&id);
    let (old, transitions_before) = (fs::read(&target).unwrap(), transitions(&dir).len());
    let review_before = fs::read(dir.join("review.json")).ok();
    let mut c = Client::open(&h);
    c.snapshot();
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id}))).unwrap();
    let overrides = common::dropping_the_first_kept(&h, &id, &doc);
    let staging = root(h.staging());
    let gate = h.shares().stall(&staging);
    c.send("review_action", json!({"job": id, "action": "refinalise", "overrides": overrides}));
    assert!(gate.wait_for_caller(common::WAIT * ci_factor()), "the check never reached the staging share");
    drop(c);
    h.restart();
    let unchanged = |h: &Harness| {
        let record = state_json(&h.job_dir(&id));
        assert_eq!(record.state, State::Filed);
        assert_eq!(transitions(&h.job_dir(&id)).len(), transitions_before, "a filed job is not resumed");
        assert_eq!(fs::read(&target).unwrap(), old);
        assert_eq!(fs::read(h.job_dir(&id).join("review.json")).ok(), review_before);
        assert!(!h.job_dir(&id).join("review-labels.json").exists());
    };
    unchanged(&h);
    // The lost check's answer reaches no engine.
    gate.release();
    h.settle();
    unchanged(&h);
}

/// Ruling T33-E19: an accepted re-filing that waits for the file-phase slot, which a second rip's Probe holds, has
/// saved nothing yet. A forced shutdown and a restart before the grant lose the queue and the answers together: the
/// job stays Filed with its file untouched, review.json as it was and no labels file.
#[test]
fn a_restart_while_a_refiling_waits_for_the_slot_leaves_the_job_filed_and_saves_nothing() {
    let (h, id) = filed_two_subs();
    let target = final_path(&h);
    let dir = h.job_dir(&id);
    let (hold, second) = common::second_rip_holds_the_slot(&h, &id);
    assert_eq!(h.state_of(&second), "Inspecting", "the second rip's job holds the slot");
    let (old, transitions_before) = (fs::read(&target).unwrap(), transitions(&dir).len());
    let review_before = fs::read(dir.join("review.json")).ok();
    let mut c = Client::open(&h);
    c.snapshot();
    let refinalise = common::refinalise_with_a_label(&h, &mut c, &id);
    assert_eq!(c.ok("review_action", refinalise.clone()), serde_json::Value::Null);
    let unchanged = |h: &Harness| {
        let record = state_json(&h.job_dir(&id));
        assert_eq!(record.state, State::Filed);
        assert_eq!(transitions(&h.job_dir(&id)).len(), transitions_before, "no ReFinalise was fed");
        assert_eq!(fs::read(&target).unwrap(), old);
        assert_eq!(fs::read(h.job_dir(&id).join("review.json")).ok(), review_before, "no answer was saved");
        assert!(!h.job_dir(&id).join("review-labels.json").exists(), "no label was saved");
    };
    unchanged(&h);
    assert_eq!(c.err("review_action", refinalise), format!("job {id} is already queued to file again"));
    h.shutdown_handle().shutdown(true);
    // The handle's request reaches the owner before this one, so the forced shutdown already waits for the Probe.
    assert_eq!(c.err("review", json!({"job": id})), "the engine is stopping (design part 3.8)");
    // RF-R5: the clients are told that the change waited, and that it does no more.
    let updates = c.pushes.iter().filter(|push| push.kind == "job_update" && push.payload["id"] == json!(id));
    let answered: Vec<bool> = updates.map(|push| push.payload.get("answered").is_some()).collect();
    assert_eq!(answered, [true, false]);
    hold.release();
    assert!(h.wait_for_exit(common::WAIT * ci_factor()), "the forced shutdown never ended");
    unchanged(&h);
    drop(c);
    h.restart();
    unchanged(&h);
    h.settle();
    unchanged(&h);
}

// ---- Title and identity answers (phase 3 pull request 4; T34-R6, T34-R11) ----

/// TMDb's record URL of the film `id`.
fn film_url(id: i64) -> String {
    lazymkv_clients::record_url(lazymkv_core::lookup::tmdb::TmdbIdentity {
        kind: lazymkv_core::lookup::tmdb::TmdbKind::Movie,
        id,
    })
}

/// The sorted file names of the job folder.
fn job_files(h: &Harness, id: &str) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(h.job_dir(id)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// T34-R11: the engine restarts while TMDb is asked for an identity answer's record. The waiting request lived in the
/// engine's memory only, so it is lost: the job stays held with nothing saved, and TMDb's late answer changes nothing.
/// The same answer, given again to the restarted engine, files the job.
#[test]
fn a_restart_while_tmdb_is_asked_loses_the_request_and_the_job_stays_held() {
    let h = harness(&["movie-direct", "movie-direct-no-identity"], settings());
    let id = common::held(&h, DISC);
    h.settle();
    let (before, files) = (fs::read(h.job_dir(&id).join("transitions.jsonl")).unwrap(), job_files(&h, &id));
    let film = json!({"identity": {"kind": "movie", "id": 900001}});
    let record = fs::read(h.tools().join("tmdb-movie-answer.json")).unwrap();
    let gate = h.http().gate(&film_url(900001));
    h.http().answer(&film_url(900001), 200, &record);
    let mut c = Client::open(&h);
    c.snapshot();
    let sent = c.send("review_action", json!({"job": id, "action": "approve", "overrides": film}));
    let asked = |h: &Harness| h.http().requests().iter().any(|(url, _)| *url == film_url(900001));
    h.wait("TMDb asked for the film", asked);
    h.restart();
    // The client's connection was closed by the stop, and no reply to the request came before that.
    while let Some(line) = c.line() {
        let reply = lazymkv_core::ipc::read_reply(line.trim_end()).unwrap();
        let answered = matches!(reply, lazymkv_core::ipc::Reply::Ok { id: Some(n), .. }
                                     | lazymkv_core::ipc::Reply::Error { id: Some(n), .. } if n == sent);
        assert!(!answered, "the lost request was answered: {line}");
    }
    let unchanged = |h: &Harness| {
        h.settle();
        assert_eq!(state_json(&h.job_dir(&id)).state, State::NeedsReview { held: Held::DispositionGate });
        assert_eq!(fs::read(h.job_dir(&id).join("transitions.jsonl")).unwrap(), before);
        assert_eq!(job_files(h, &id), files, "nothing is saved");
        assert!(!h.library().join("Synthetic Movie (2001) {tmdb-900001}").exists());
    };
    unchanged(&h);
    gate.open();
    unchanged(&h);
    // The restarted engine has no request waiting for the job, so the same answer is taken and the job files.
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film}));
    let record = wait_for_file_end(&h, &id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    assert!(final_path(&h).is_file());
    assert!(h.job_dir(&id).join("tmdb-record.json").is_file());
}

/// Review Focus 3: the rivals are assigned as the film and the cut "Extended Cut", and the engine stops while the
/// second title is remuxed, after the first title's remux ended. The restarted engine resumes Remuxing with the plan
/// made from the answers, remuxes both titles again and files both editions.
#[test]
fn a_restart_in_the_second_titles_remux_files_both_editions() {
    let h = harness(&["movie-direct", "movie-direct-rivals"], settings());
    // The second remux hangs without a progress line and must last until the restart.
    common::hold_without_watchdogs(&h);
    let id = common::held(&h, DISC);
    common::rivals(&h, Some("t01-00801"));
    let mut c = Client::open(&h);
    c.snapshot();
    let answers = json!({"titles": [{"title": 0, "role": "feature"},
                                    {"title": 1, "role": "cut", "edition": "Extended Cut"}]});
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": answers}));
    let partials = h.library().join(".lazymkv-partial");
    let second = partials.join(format!("{id}-t01-00801.mkv.partial"));
    // The hanging remux writes its partial file before it hangs, so the file says the second remux has started.
    h.wait("the second title's remux", |_| second.is_file());
    assert_eq!(h.state_of(&id), "Remuxing");
    assert_eq!((common::remuxes_of(&h, "t00-00800"), common::remuxes_of(&h, "t01-00801")), (1, 1));
    let plan = state_json(&h.job_dir(&id)).plan.unwrap();
    common::rivals(&h, None);
    drop(c);
    h.restart();
    let record = wait_for_file_end(&h, &id);
    assert_eq!(record.state, State::Filed, "{:?}", record.message);
    let lines = transitions(&h.job_dir(&id));
    let restarted = lines.iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. }))).unwrap();
    assert_eq!(restarted.old, Some(State::Remuxing));
    assert_eq!(restarted.actions, vec![Action::DeletePartialFile, Action::Remux]);
    assert_eq!(record.plan.unwrap(), plan, "the plan made from the answers is kept");
    assert_eq!((common::remuxes_of(&h, "t00-00800"), common::remuxes_of(&h, "t01-00801")), (2, 2));
    let folder = h.library().join("Synthetic Movie (2001) {tmdb-900001}");
    let mut names: Vec<String> =
        fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "Synthetic Movie (2001) {tmdb-900001} - 1080p Extended Cut.mkv",
            "Synthetic Movie (2001) {tmdb-900001} - 1080p Theatrical Cut.mkv",
        ]
    );
    let read = |name: &str| fs::read(folder.join(format!("Synthetic Movie (2001) {{tmdb-900001}} - 1080p {name}.mkv")));
    assert_eq!(read("Theatrical Cut").unwrap(), b"lazymkv-remux t00-00800");
    assert_eq!(read("Extended Cut").unwrap(), b"lazymkv-remux t01-00801");
    let left: Vec<_> = fs::read_dir(&partials).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Review Focus 3, T35-R12: the mark of a struggling drive lives in the owner thread's memory only. A restart while a
/// rip is marked starts with no job marked: the snapshot shows the job unmarked, and its record never holds the mark.
#[test]
fn a_restart_starts_with_no_job_struggling() {
    let h = harness(&[DISC, "movie-direct-hang"], settings());
    // The hanging rip makes no progress, so a 100 ms stall marks it at once.
    h.set_limits(Limits { stall: Duration::from_millis(100), ..patient_limits() });
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    h.insert("tok0", DISC);
    h.deliver();
    let id = loop {
        let envelope = c.push();
        if envelope.kind == "job_update" && envelope.payload["struggling"] == json!(true) {
            break envelope.payload["id"].as_str().unwrap().to_string();
        }
    };
    drop(c);
    // The rip that runs again after the restart is not marked within this test.
    h.set_limits(patient_limits());
    h.restart();
    let mut c = Client::open(&h);
    let snapshot = c.snapshot();
    let jobs = snapshot["jobs"].as_array().unwrap();
    let job = jobs.iter().find(|job| job["id"] == json!(id)).unwrap_or_else(|| panic!("{snapshot}"));
    assert_eq!(job["struggling"], json!(false), "{job}");
    let saved = fs::read(h.job_dir(&id).join("state.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    assert!(saved.get("struggling").is_none(), "{saved}");
}

/// Review Focus 3, T35-R23: a crash after the owner marked a filed job's rip for early deletion and before the rip was
/// deleted leaves the day in the record and the rip on staging, as this test writes them. After the restart the next
/// cleanup pass deletes the rip, keeps the `replaced` folder with its file, and refuses a fix-after from the record.
#[test]
fn a_restart_after_the_mark_lets_the_next_pass_delete_the_rip() {
    let h = harness(&[DISC], settings());
    h.insert("tok0", DISC);
    h.run_until("Filed");
    let id = only_job(&h);
    let folder = h.staging().join(&id);
    assert!(folder.join("rip").join(KEY).is_dir());
    let moved = folder.join("replaced").join("Film - 1080p.mkv");
    fs::create_dir_all(moved.parent().unwrap()).unwrap();
    fs::write(&moved, b"owner's film").unwrap();
    let path = h.job_dir(&id).join("state.json");
    let mut record = state_json(&h.job_dir(&id));
    record.rip_deleted_unix = Some(1_792_800_000);
    fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    h.restart();
    assert!(folder.join("rip").is_dir(), "the rip went before the pass");
    h.run_cleanup();
    let left: Vec<String> =
        fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(left, ["replaced"]);
    assert_eq!(fs::read(&moved).unwrap(), b"owner's film");
    let line = format!("cleanup: {id}: deleted its staging folder but its replaced folder");
    assert_eq!(h.engine_log().matches(&line).count(), 1, "{}", h.engine_log());
    h.run_cleanup();
    assert_eq!(h.engine_log().matches(&line).count(), 1, "a pass with only replaced left wrote again");
    let mut c = Client::open(&h);
    c.snapshot();
    let refused = c.err("review_action", json!({"job": id, "action": "refinalise"}));
    assert!(refused.starts_with(&format!("job {id}'s rip was deleted on 2026-10-24 ")), "{refused}");
}

/// Review Focus 3, design parts 9.4 and 9.5 (T35-R18, T35-R25): a restart while a job waits for space arms its
/// ten-minute check again, and that check asks for room again. Filed job A's rip is on another staging root, which the
/// fake shares take as another volume, so job W, short of room, finds nothing to delete and waits. That root is then
/// put on the staging volume and the engine started again: with no cleanup pass scheduled, the restart itself deletes
/// nothing, and W's timed check takes A's rip and W is filed, with no request after its disc went in.
#[test]
fn a_restart_while_a_job_waits_for_space_asks_for_room_again() {
    let h = harness(&[DISC], settings());
    h.insert("tok0", DISC);
    h.run_until("Filed");
    let a = only_job(&h);
    // A's staging folder and its own staging root move to a second root.
    let second = h.staging().with_file_name("staging-2");
    fs::create_dir_all(&second).unwrap();
    fs::rename(h.staging().join(&a), second.join(&a)).unwrap();
    let path = h.job_dir(&a).join("settings.json");
    let mut own: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    own["staging_root"] = json!(root(&second));
    fs::write(&path, serde_json::to_vec_pretty(&own).unwrap()).unwrap();
    fs::remove_file(final_path(&h)).unwrap();
    let staging = root(h.staging());
    h.shares().set_free(&staging, 1);
    h.restart();
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("rip_again", json!({"job": a}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    h.deliver();
    let w = a.replace("-1", "-2");
    c.until_state(Some(&w), "AwaitingSpace");
    h.settle();
    assert!(second.join(&a).join("rip").join(KEY).is_dir(), "a rip on another volume went");
    assert_eq!(h.timers().pending(), vec![lazymkv_engine::SPACE_CHECK_MINUTES]);
    drop(c);
    h.shares().same_volume(&staging, &root(&second));
    h.restart();
    h.settle();
    assert_eq!(h.state_of(&w), "AwaitingSpace");
    let kept = second.join(&a).join("rip").join(KEY).is_dir();
    assert!(kept, "with no cleanup pass scheduled, the restart itself deleted A's rip");
    assert_eq!(h.timers().pending(), vec![lazymkv_engine::SPACE_CHECK_MINUTES]);
    h.shares().set_free_after(&staging, 1, u64::MAX);
    h.timers().fire_lasting(lazymkv_engine::SPACE_CHECK_MINUTES);
    h.wait("W filed", |h| matches!(h.state_of(&w).as_str(), "Filed" | "Failed"));
    h.settle();
    assert_eq!(h.state_of(&w), "Filed", "{:?}", h.record(&w).message);
    assert!(transitions(&h.job_dir(&w)).iter().any(|t| t.event == Some(Event::SpaceFreed)));
    assert!(!second.join(&a).join("rip").exists(), "A's rip was not taken");
    assert!(h.record(&a).rip_deleted_unix.is_some());
    let line = format!("cleanup: {a}: its rip is deleted early to make room for job {w}");
    let log = fs::read_to_string(h.job_dir(&w).join("job.log")).unwrap();
    assert!(log.contains(&line), "{log}");
}

/// T36-R16, design part 9.6 (phase 3 pull request 6, Task 11): an engine stopped during an extraction resumes it at the
/// restart with the disc phase's token. The title's own `extract\<key>\` folder is emptied and the title extracted
/// again, the complete copy is kept, and the job files. A disc found in a drive at the restart is an arrival that
/// waits for the extraction: no job is made for it and no `makemkvcon` reads it until the extraction has ended.
#[test]
fn a_restart_during_an_extraction_empties_the_title_and_extracts_it_again() {
    let h = harness(&["movie-direct", "movie-direct-copy-plan", "movie-direct-copy"], common::copy_only());
    fs::write(h.tools().join("makemkvcon64.json"), common::hanging(&h, KEY, 3)).unwrap();
    common::hold_without_watchdogs(&h);
    let id = common::held_after_copy(&h, DISC);
    let mut c = Client::open(&h);
    c.snapshot();
    common::approve_titles(&mut c, &id, 0);
    common::wait_taken(&h, "4");
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct-copy/makemkvcon64.json");
    fs::copy(base, h.tools().join("makemkvcon64.json")).unwrap();
    let title = h.staging().join(&id).join("extract").join(KEY);
    fs::write(title.join("left-by-the-stop.bin"), b"partial").unwrap();
    let copied = h.staging().join(&id).join("backup").join("BDMV").join("STREAM").join("00001.m2ts");
    let copy = fs::read(&copied).unwrap();
    drop(c);
    let again = common::ProbeHold::on(&h, &["mkv", "file:", KEY]);
    // Queued now and handed over while no engine runs, so the disc is in tok0 when the new engine starts.
    h.remove("tok0");
    h.insert("tok0", "disc-b");
    h.restart();
    h.scan_waits_for_lookups(false);
    assert!(again.wait_reached(), "the extraction was not resumed");
    let reads = |h: &Harness| {
        h.spawns().iter().filter(|spawn| spawn.program.to_string_lossy().contains("makemkvcon")).count()
    };
    let runs = reads(&h);
    h.settle();
    assert_eq!(job_ids(&h), vec![id.clone()], "a job was made for the disc in tok0");
    assert_eq!(reads(&h), runs, "a makemkvcon started during the extraction");
    again.release();
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let second = format!("{}-1", h.fingerprint("disc-b").to_ascii_lowercase());
    h.wait("the second disc's job", |h| job_ids(h).contains(&second) && h.state_of(&second) == "NeedsReview");
    let resumed = h.transitions(&id).into_iter().find(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    let resumed = resumed.expect("the extraction was resumed");
    assert_eq!(resumed.new, State::Extracting);
    assert_eq!(resumed.actions, [Action::EmptyTitleDirectory, Action::ExtractTitle]);
    assert!(!title.join("left-by-the-stop.bin").exists(), "the title's folder was not emptied");
    assert!(title.join("title_t00.mkv").is_file());
    let extractions = h.spawns().into_iter().filter(|spawn| {
        spawn.args.iter().any(|arg| arg == "mkv") && spawn.args.last().is_some_and(|dir| dir.ends_with(KEY))
    });
    assert_eq!(extractions.count(), 2);
    assert_eq!(fs::read(&copied).unwrap(), copy, "the copy was not kept");
    // PU5-R4: a title verified in Extracting was read from the copy, so it is not counted as read from the disc.
    assert_eq!(h.record(&id).titles_read, 0);
}

/// T42-R15 (design part 7.4, Review Focus 5): a TV disc whose name a film shares waits in `AwaitingLookup` for the
/// show's record. Its `lookup-status.txt` keeps the film's line as `tmdb-replaced`, so the engine that starts again
/// reads the show's record as still owed and asks for it, not the film's; once TMDb answers, the job ends held for
/// `tv_unmapped` with the show's record (`tv-name-show-and-film`, made-up show 900301 and film 900302).
#[test]
fn a_restart_while_the_shows_record_is_pending_asks_for_it_again() {
    use lazymkv_clients::{record_url, season_url};
    use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
    let show = TmdbIdentity { kind: TmdbKind::Tv, id: 900301 };
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900302 };
    let h = Harness::with_shows(
        Path::new(env!("CARGO_BIN_EXE_fake-tool")),
        &["movie-direct", "tv-direct-unmapped", "tv-name-show-and-film"],
        settings(),
    );
    h.insert("tok0", DISC);
    let id = first_job(&h);
    h.wait("AwaitingLookup", |h| h.state_of(&id) == "AwaitingLookup");
    h.settle();
    let status = fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap();
    assert!(status.contains("tmdb tv/900301 000\ntmdb-replaced movie/900302 200\n"), "{status}");
    let asked = |h: &Harness, url: &str| h.http().requests().iter().filter(|(found, _)| found == url).count();
    let before = asked(&h, &record_url(show));
    h.restart();
    // The engine that starts again arms the job's hourly timer (T3-20-b); its round asks for the show's record.
    h.fire_timers();
    h.wait("the show's record is asked again", |h| asked(h, &record_url(show)) > before);
    h.settle();
    assert_eq!(h.state_of(&id), "AwaitingLookup", "{:?}", h.record(&id).message);
    assert_eq!(asked(&h, &record_url(film)), 1, "the film's record is not asked again");
    let record = fs::read(h.tools().join("tmdb-tv-answer.json")).unwrap();
    let season = fs::read(h.tools().join("tmdb-season-answer.json")).unwrap();
    h.http().answer(&record_url(show), 200, &record);
    h.http().answer(&season_url(show.id, 1), 200, &season);
    h.fire_timers();
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "NeedsReview", "{:?}", h.record(&id).message);
    let held = h.notifications().into_iter().filter(|n| n.job_id.as_deref() == Some(id.as_str()));
    let reasons: Vec<Vec<ReviewReason>> = held
        .filter_map(|n| match n.event {
            NotifyEvent::NeedsReview { reasons } => Some(reasons),
            _ => None,
        })
        .collect();
    assert!(reasons.last().is_some_and(|last| last.contains(&ReviewReason::TvUnmapped)), "{reasons:?}");
    let plan = h.record(&id).plan.expect("a plan");
    assert_eq!(plan.identity.tmdb, Some(show));
    let status = fs::read_to_string(h.job_dir(&id).join("lookup-status.txt")).unwrap();
    for line in ["tmdb tv/900301 200", "tmdb-replaced movie/900302 200", "season-1 200"] {
        assert!(status.lines().any(|found| found == line), "{line}: {status}");
    }
    assert_eq!(asked(&h, &record_url(film)), 1);
}

/// Review Focus 3, T42-R8: the engine stops right after the gate's `Decided` transition is persisted, and the session
/// file is removed, as if the engine had stopped before writing it. The re-decide after the restart is a way through
/// the gate, so the job files and the session is written.
#[test]
fn a_restart_after_the_gate_and_before_the_space_check_still_writes_the_session() {
    let h = Harness::with_shows(
        Path::new(env!("CARGO_BIN_EXE_fake-tool")),
        &["movie-direct", "tv-mapped-season"],
        settings(),
    );
    h.insert("tok0", DISC);
    h.run_until("Decided");
    let id = only_job(&h);
    let session = h.data().join("sessions").join("900201-s01.json");
    fs::remove_file(&session).unwrap();
    h.restart();
    h.wait("the job ends", |h| ["Filed", "NeedsReview", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let text = fs::read_to_string(&session).unwrap_or_else(|error| panic!("the session is written: {error}"));
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["discs"], json!([h.fingerprint(DISC)]));
    assert_eq!(value["assigned"].as_array().map(Vec::len), Some(4), "{text}");
}

// What a restart finds of the measuring passes (the what-to-keep design, part 10).

const LEVELS_ALONE: &str = "audio-levels-20ms-1-2";

/// A job whose levels were measured, alone or with the `evidence`. It waits for TMDb, with its return to Inspecting.
fn measured_and_waiting(evidence: bool) -> (Harness, String) {
    let scenarios = [DISC, "movie-direct-two-audio", "movie-direct-two-subs-lookup-late"];
    let mut settings = settings();
    settings["keep_tuning_evidence"] = json!(evidence);
    let h = harness(&scenarios, settings);
    let id = format!("{}-1", h.fingerprint(DISC).to_ascii_lowercase());
    let record = h.job_dir(&id).join("tmdb-record.json");
    h.on_spawn(&["-show_streams"], move || {
        let mut copy: serde_json::Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
        copy["fetched_at"] = json!("2026-01-01");
        fs::write(&record, copy.to_string()).unwrap();
    });
    h.insert("tok0", DISC);
    h.run_until("AwaitingLookup");
    assert!(h.job_dir(&id).join(KEY).join(LEVELS_ALONE).join("manifest.txt").is_file());
    assert_eq!(h.staging().join(&id).join("tuning").exists(), evidence, "only the evidence is staged");
    (h, id)
}

/// The decodes of the level pass.
fn level_runs(h: &Harness) -> usize {
    h.spawns().iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "-/filter_complex")).count()
}

/// Gives job.log once the job is decided.
fn log_once_decided(h: &Harness, id: &str) -> String {
    let decided = |line: &Transition| matches!(line.event, Some(Event::DecisionDone { .. }));
    h.wait("DecisionDone", |h| h.transitions(id).iter().any(decided));
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

/// Whether the evidence is measured too is fixed with the passes, so what the job's own setting says later changes
/// nothing of a title that was measured.
#[test]
fn a_restart_follows_passes_json_not_the_setting() {
    for (evidence, line) in [
        (false, "t00-00800: the passes do not run again: what they found is there"),
        (true, "t00-00800: steps 10 and 10a skipped: the staged tuning folder is complete"),
    ] {
        let (h, id) = measured_and_waiting(evidence);
        let path = h.job_dir(&id).join("settings.json");
        let mut own: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(own["keep_tuning_evidence"], json!(evidence));
        own["keep_tuning_evidence"] = json!(!evidence);
        fs::write(&path, own.to_string()).unwrap();
        h.restart();
        h.fire_timers();
        let log = log_once_decided(&h, &id);
        assert_eq!(level_runs(&h), 1, "the levels are not measured again: {evidence}\n{log}");
        assert_eq!(log.matches(line).count(), 1, "{evidence}\n{log}");
        assert_eq!(h.staging().join(&id).join("tuning").exists(), evidence);
    }
}

#[test]
fn a_stop_in_the_level_pass_measures_again() {
    let (h, id) = measured_and_waiting(false);
    let folder = h.job_dir(&id).join(KEY).join(LEVELS_ALONE);
    fs::remove_file(folder.join("manifest.txt")).unwrap();
    fs::write(folder.join("leftover.txt"), "x").unwrap();
    h.restart();
    h.fire_timers();
    let log = log_once_decided(&h, &id);
    assert_eq!(level_runs(&h), 2);
    assert!(folder.join("manifest.txt").is_file() && !folder.join("leftover.txt").exists());
    let line = "t00-00800: an earlier measure was not complete, so what it left was deleted and the passes run again";
    assert_eq!(log.matches(line).count(), 1);
}

#[test]
fn a_job_from_before_the_update_goes_on_as_it_began() {
    let h = harness(&[DISC, "movie-direct-two-audio"], settings());
    h.insert("tok0", DISC);
    h.run_until("Ejected");
    let id = only_job(&h);
    let path = h.job_dir(&id).join("settings.json");
    let mut own: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(own.as_object_mut().unwrap().remove("keep").is_some());
    fs::write(&path, own.to_string()).unwrap();
    h.restart();
    let log = log_once_decided(&h, &id);
    let label = h.job_dir(&id).join(KEY);
    assert!(!label.join("passes.json").exists());
    assert!(!log.contains(": due: ") && !log.contains(": skipped: "), "{log}");
    assert_eq!(level_runs(&h), 0);
    assert!(label.join("streamhash.txt").is_file());
    assert!(h.staging().join(&id).join("tuning").join(KEY).join("streamhash.txt").is_file());
    let doc: serde_json::Value = serde_json::from_slice(&fs::read(label.join("decide.json")).unwrap()).unwrap();
    assert_eq!(doc.get("passes"), None);
}

#[test]
fn a_new_versions_first_start_keeps_the_records_as_they_were() {
    let h = harness(&["movie-direct"], settings());
    let kept = || fs::read_dir(h.data().join("backups")).map_or(0, |dir| dir.count());
    h.insert("tok0", DISC);
    h.run_until("Ripping");
    assert_eq!(kept(), 0, "the harness's version is the last one");
    let dir = h.job_dir(&only_job(&h));
    let before = fs::read(dir.join("transitions.jsonl")).unwrap();
    fs::write(h.data().join("last-version.txt"), "0.0.9\n").unwrap();
    h.restart();
    h.run_until("Filed");
    assert_ne!(fs::read(dir.join("transitions.jsonl")).unwrap(), before);
    let file = fs::read_dir(h.data().join("backups")).unwrap().next().unwrap().unwrap();
    assert!(file.file_name().to_str().unwrap().starts_with("0.0.9-"));
    let archive = fs::read(file.path()).unwrap();
    assert_eq!(ustar_entry(&archive, "transitions.jsonl"), Ok(Some(&before[..])));
    let log = h.engine_log();
    let this_start = log.rsplit_once("engine started (lazymkv ").unwrap().1;
    let next = this_start.lines().nth(1).unwrap();
    assert!(next.contains("the settings and records of version 0.0.9 are kept in backups/"), "{next}");
    h.restart();
    assert_eq!(kept(), 1);
}
