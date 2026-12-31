//! The job-owner loop over ScriptedSteps (design parts 4.4, 5.4, 7.3; K8, L1a, L2).

use super::*;
use crate::testkit::{ci_factor, Harness, StepScript};
use crate::StepResult;
use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::job::{Action, Event, Failure, FailureClass, NotifyEvent, State, WaitReason};
use lazymkv_core::plan::Mode;
use lazymkv_core::refusal::RefusalCode;
use serde_json::json;

mod pace;
mod places;

fn ok(event: Event) -> StepScript {
    StepScript::Result(StepResult { event: Some(event), message: None })
}

fn failure(class: FailureClass) -> Failure {
    Failure { class, output: None }
}

/// One title, from RunScan to Ejected.
fn disc_phase() -> Vec<(&'static str, StepScript)> {
    vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", ok(Event::PlanDone { mode: Mode::Direct })),
        ("CheckSpace", ok(Event::SpaceOk)),
        ("RipTitle", ok(Event::TitleRipped)),
        ("VerifyFile", ok(Event::TitleVerified { last: true })),
        ("Eject", ok(Event::Ejected)),
    ]
}

/// Ends a script that reaches Ejected: from Task 24 on, the file-phase slot runs Probe after Ejected, and this entry
/// fails the job there so that it releases the slot. Before Task 24 it is never used.
fn probe_fails() -> (&'static str, StepScript) {
    ("Probe", ok(Event::ProbeFailed { failure: failure(FailureClass::Unknown) }))
}

/// Whether a transition into `state` was persisted. The tests wait on this rather than on the current state, because
/// from Task 24 on a job moves past Ejected at once.
fn reached(h: &Harness, id: &str, state: &str) -> bool {
    h.transitions(id).iter().any(|line| line.new.as_str() == state)
}

fn id_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

fn arrival(drive: &str, fingerprint: &str) -> Arrival {
    let meta = DiscMeta {
        volume_label: "X".into(), format: Some("bluray".into()), fingerprint: Some(fingerprint.into()),
        disc_id: None, file_count: 1, total_bytes: 1, captured_unix: 1,
    };
    Arrival { drive: drive.into(), root: PathBuf::from("/x"), number: 1, meta, label: "X".into() }
}

#[test]
fn a_new_disc_persists_detected_then_fingerprinted() {
    let h = Harness::new_scripted(vec![("RunScan", StepScript::Hang)], json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("RunScan called", |h| h.steps().calls() == ["RunScan"]);
    let lines = h.transitions(&id);
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[0].event.clone(), lines[0].old.clone()), (None, None));
    assert_eq!((lines[0].new.clone(), lines[0].actions.clone()), (State::Detected, vec![Action::Fingerprint]));
    assert_eq!(lines[1].event, Some(Event::FingerprintDone));
    assert_eq!(lines[1].old, Some(State::Detected));
    assert_eq!((lines[1].new.clone(), lines[1].actions.clone()), (State::Fingerprinted, vec![Action::RunScan]));
    let record = h.record(&id);
    assert_eq!((record.format.as_str(), record.drive.as_str(), record.profile.as_str()), ("lazymkv job v1", "tok0", "job.mmcp.xml"));
    assert_eq!(record.fingerprint, h.fingerprint("disc-a"));
    for file in ["meta.json", "files.json", "nav/BDMV/index.bdmv", "settings.json", "state.json", "transitions.jsonl"] {
        assert!(h.job_dir(&id).join(file).is_file(), "{file}");
    }
}

#[test]
fn already_ripped_sends_already_ripped_and_ejects_outside_the_reducer() {
    let h = Harness::new_scripted(disc_phase(), json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("Ejected", |h| reached(h, &id, "Ejected"));
    h.remove("tok0");
    h.settle();
    let lines = h.transitions(&id).len();
    h.insert("tok0", "disc-a");
    h.wait("already_ripped", |h| h.notifications().iter().any(|n| n.event == NotifyEvent::AlreadyRipped));
    h.settle();
    let sent = h.notifications();
    let events: Vec<NotifyEvent> = sent.iter().map(|n| n.event.clone()).collect();
    assert_eq!(events, vec![NotifyEvent::DiscDone, NotifyEvent::AlreadyRipped]);
    let done = &sent[0];
    assert_eq!((done.job_id.as_deref(), done.drive.as_deref()), (Some(id.as_str()), Some("tok0")));
    assert_eq!(done.fingerprint.as_deref(), Some(h.fingerprint("disc-a").as_str()));
    // The scripted steps make no plan, so both messages name the disc by its own name.
    assert_eq!(done.message, "The disc \"DISC-A\": the disc is out. You can put in the next one.");
    let again = format!(
        "The disc \"DISC-A\": this disc was ripped before, so it comes out again. To rip it once more: lazymkvctl \
         rip-again {id}"
    );
    assert_eq!(sent[1].message, again);
    assert_eq!(h.ejector().calls(), vec!["tok0".to_string()]);
    assert_eq!(h.transitions(&id).len(), lines);
    assert_eq!(h.job_ids(), vec![id]);
    assert_eq!(h.drives_json()["drives"]["tok0"], json!({"fingerprint": null, "handled": false}));
}

/// SP-E106: the message before it says that the disc comes out. It is in another drive now than the one it was copied
/// in, and that is the drive to go to.
#[test]
fn an_already_ripped_disc_that_the_drive_keeps_is_to_be_taken_out_by_hand() {
    let h = Harness::new_scripted(disc_phase(), json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("Ejected", |h| reached(h, &id, "Ejected"));
    h.remove("tok0");
    h.settle();
    let lines = h.transitions(&id).len();
    h.ejector().fail_next("stuck");
    h.insert("tok1", "disc-a");
    h.wait("eject_failed", |h| h.notifications().iter().any(|n| n.event == NotifyEvent::EjectFailed));
    assert!(h.engine_log().contains("tok1: the eject of an already ripped disc failed: stuck"));
    let sent = h.notifications();
    let events: Vec<NotifyEvent> = sent.iter().map(|n| n.event.clone()).collect();
    assert_eq!(events, [NotifyEvent::DiscDone, NotifyEvent::AlreadyRipped, NotifyEvent::EjectFailed]);
    let stuck = &sent[2];
    assert_eq!((stuck.job_id.as_deref(), stuck.drive.as_deref()), (Some(id.as_str()), Some("tok1")));
    assert_eq!(stuck.fingerprint.as_deref(), Some(h.fingerprint("disc-a").as_str()));
    let said = "I am done with the disc, but the drive did not let it go. Take it out by hand.";
    let about = "The disc \"DISC-A\"";
    assert_eq!(stuck.message, format!("{about}: {said}"));
    assert_eq!(stuck.plain, Some(Plain { about: about.into(), said: said.into(), details: None }));
    assert_eq!((h.ejector().calls(), h.transitions(&id).len()), (vec!["tok1".to_string()], lines));

    // It is put in once more, and the drive lets it go.
    h.remove("tok1");
    h.insert("tok1", "disc-a");
    h.wait("the second eject", |h| h.ejector().calls().len() == 2);
    h.settle();
    let again: Vec<NotifyEvent> = h.notifications()[3..].iter().map(|n| n.event.clone()).collect();
    assert_eq!(again, [NotifyEvent::AlreadyRipped]);
}

/// The disc's own name is read from the job folder's local files; with a meta.json that cannot be read, the drive
/// names the disc.
#[test]
fn a_job_whose_meta_json_cannot_be_read_is_named_by_its_drive() {
    let h = Harness::new_scripted(disc_phase(), json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("Ejected", |h| reached(h, &id, "Ejected"));
    h.remove("tok0");
    h.settle();
    std::fs::write(h.job_dir(&id).join("meta.json"), "not json").unwrap();
    h.insert("tok0", "disc-a");
    h.wait("already_ripped", |h| h.notifications().iter().any(|n| n.event == NotifyEvent::AlreadyRipped));
    let again = format!(
        "The disc in drive tok0: this disc was ripped before, so it comes out again. To rip it once more: \
         lazymkvctl rip-again {id}"
    );
    assert_eq!(h.notifications().last().map(|sent| sent.message.clone()), Some(again));
}

#[test]
fn a_second_drives_disc_queues_and_starts_at_the_first_jobs_ejected() {
    let mut token = DiscToken::default();
    assert!(token.take("a-1"));
    assert!(!token.take("b-1"));
    token.wait(Waiting::Arrival(arrival("tok1", "B")));
    assert!(token.after("a-1", &State::Ripping, &[Action::VerifyFile]).is_none());
    assert!(token.after("a-1", &State::RipVerified { after_copy: false }, &[Action::Eject]).is_none());
    let next = token.after("a-1", &State::Ejected { after_copy: false }, &[Action::Notify { event: NotifyEvent::DiscDone }]);
    let Some(Waiting::Arrival(found)) = next else { panic!("the queued arrival was not taken at Ejected") };
    assert_eq!(found.drive, "tok1");
    assert_eq!(token.holder(), None);
    assert!(!keeps_token(&State::Ripping, &[Action::WaitForDisc]));
    assert!(!keeps_token(&State::AwaitingSpace { return_to: Box::new(State::Planned { mode: Mode::Direct }) }, &[]));
}

/// WR-R14: while the token is paused no job gets it and its queue gives nothing, but the job that has it keeps it, and
/// a MakeMKV check may take it.
#[test]
fn a_paused_token_goes_to_a_check_and_to_no_job() {
    let mut token = DiscToken::default();
    assert!(token.take("a-1"));
    token.wait(Waiting::Arrival(arrival("tok1", "B")));
    token.pause(true);
    assert!(token.take("a-1"), "its holder has it still");
    assert!(token.after("a-1", &State::Ripping, &[Action::VerifyFile]).is_none());
    let done = [Action::Notify { event: NotifyEvent::DiscDone }];
    assert!(token.after("a-1", &State::Ejected { after_copy: false }, &done).is_none());
    assert_eq!(token.holder(), None, "its holder gave it back");
    assert!(!token.take("a-1"));
    assert!(token.take(CHECK_HOLDER));
    assert!(token.after(CHECK_HOLDER, &State::Discarded, &[]).is_none());
    assert_eq!(token.holder(), None);
    token.pause(false);
    assert!(matches!(token.next_free(), Some(Waiting::Arrival(found)) if found.drive == "tok1"));
    assert!(token.take("a-1"));
}

/// WR-R18: a stop keeps what waits for the token, but no arrival, since the disc is found in its drive again.
#[test]
fn the_tokens_queue_gives_its_events_and_keeps_its_arrivals() {
    let mut token = DiscToken::default();
    assert!(token.take("a-1"));
    token.wait(Waiting::Return("c-1".to_string(), Event::NetworkRetry));
    token.wait(Waiting::Arrival(arrival("tok1", "B")));
    token.wait(Waiting::Retry("b-1".to_string()));
    let events = [("c-1".to_string(), Event::NetworkRetry), ("b-1".to_string(), Event::Retry)];
    assert_eq!(token.take_events(), events);
    assert_eq!(token.take_events(), []);
    assert!(token.queued_arrival("tok1"));
}

/// T36-R16, T36-R23: an extraction runs `makemkvcon`, so a job in Extracting keeps the disc phase's token through its
/// steps, and a disc that arrives meanwhile waits in the queue. The job gives the token up when it waits, and the
/// arrival is taken then; it gives it up as well when it leaves Extracting for the file phase or fails.
#[test]
fn an_extracting_job_keeps_the_token_and_gives_it_up_when_it_waits() {
    for state in [State::Extracting, State::Ripping, State::Copying] {
        assert!(keeps_token(&state, &[]), "{state:?}");
    }
    let waiting = State::AwaitingShare { return_to: Box::new(State::Extracting) };
    let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Extracting) };
    for state in [waiting.clone(), failed, State::Inspecting, State::NeedsReview { held: Held::AfterCopy }] {
        assert!(!keeps_token(&state, &[]), "{state:?}");
    }
    let mut token = DiscToken::default();
    assert!(token.take("a-1"));
    token.wait(Waiting::Arrival(arrival("tok0", "B")));
    assert!(token.after("a-1", &State::Extracting, &[Action::CheckSpace]).is_none());
    assert!(token.after("a-1", &State::Extracting, &[Action::ExtractTitle]).is_none());
    assert!(token.after("a-1", &State::Extracting, &[Action::VerifyFile]).is_none());
    assert_eq!(token.holder(), Some("a-1"));
    let next = token.after("a-1", &waiting, &[]);
    let Some(Waiting::Arrival(found)) = next else { panic!("the queued arrival was not taken at the wait") };
    assert_eq!(found.drive, "tok0");
    assert_eq!(token.holder(), None);
    assert!(token.take("a-1"));
    assert!(token.after("a-1", &State::Inspecting, &[Action::Probe]).is_none());
    assert_eq!(token.holder(), None, "the token outlived the extraction");
}

/// Review round 1 of pull request 3 (R27; Rulings W23, T3-20-b): the events kept after a refused persist are those
/// nothing else feeds again. An AwaitingLookup job's LookupPending, LookupAnswered or EngineRestart ends its hourly
/// timer chain when lost, and an AwaitingMakeMkv job's MakeMkvChanged is lost for good; a re-check's return, a slot
/// delivery `grant_next` undoes, and a RipAgain are not kept.
#[test]
fn the_events_kept_after_a_refused_persist_are_those_nothing_else_feeds_again() {
    let ejected = State::Ejected { after_copy: false };
    let waiting = |make: fn(Box<State>) -> State, back: State| make(Box::new(back));
    let lookup = waiting(|return_to| State::AwaitingLookup { return_to }, ejected.clone());
    let makemkv = waiting(|return_to| State::AwaitingMakeMkv { return_to }, State::Scanned);
    let kept = [
        (State::Planned { mode: Mode::Direct }, Event::SpaceOk),
        (State::RipVerified { after_copy: false }, Event::Ejected),
        (ejected.clone(), Event::FilePhaseSlot),
        (ejected.clone(), Event::LookupPending),
        (lookup.clone(), Event::LookupPending),
        (lookup.clone(), Event::LookupAnswered),
        (lookup.clone(), Event::EngineRestart { disc_present: false }),
        (makemkv, Event::MakeMkvChanged),
        (State::Ejected { after_copy: true }, Event::HoldForReview { reasons: vec![ReviewReason::TitleAmbiguous] }),
    ];
    for (state, event) in &kept {
        assert!(kept_on_refusal(state, event), "{state:?} {event:?} is not kept");
    }
    let tool = lazymkv_core::job::Tool::Makemkvcon;
    let not_kept = [
        (waiting(|return_to| State::AwaitingShare { return_to }, State::Ripping), Event::ShareBack),
        (waiting(|return_to| State::AwaitingSpace { return_to }, State::Ripping), Event::SpaceFreed),
        (waiting(|return_to| State::AwaitingTool { return_to }, State::Fingerprinted), Event::ToolFound { tool }),
        (State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) }, Event::Retry),
        (
            State::NeedsReview { held: lazymkv_core::job::Held::DispositionGate },
            Event::ReviewApproved { overrides: Overrides::default(), approved_reasons: vec![] },
        ),
        (lookup, Event::RipAgain),
        (ejected, Event::RipAgain),
    ];
    for (state, event) in &not_kept {
        assert!(!kept_on_refusal(state, event), "{state:?} {event:?} is kept");
    }
}

#[test]
fn a_queued_disc_that_is_removed_leaves_the_queue() {
    let h = Harness::new_scripted(vec![("RunScan", StepScript::Hang)], json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("disc-a scanning", |h| h.steps().calls() == ["RunScan"]);
    h.insert("tok1", "disc-b");
    let b = h.fingerprint("disc-b");
    h.wait("disc-b queued", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(b));
    assert_eq!(h.drives_json()["drives"]["tok1"]["handled"], json!(false));
    h.remove("tok1");
    h.wait("tok1 empty", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(null));
    h.remove("tok0");
    h.settle();
    assert_eq!(h.job_ids(), vec![a]);
    assert_eq!(h.steps().calls(), ["RunScan"]);
}

#[test]
fn a_disc_pulled_mid_rip_waits_for_its_disc_and_frees_the_token() {
    let mut script = disc_phase();
    script[3] = ("RipTitle", StepScript::Hang);
    script.push(("RunScan", StepScript::Hang));
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("ripping", |h| h.steps().calls().last().map(String::as_str) == Some("RipTitle"));
    h.remove("tok0");
    h.wait("MediaRemoved", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaRemoved));
    let last = h.transitions(&a).pop().unwrap();
    assert_eq!((last.new, last.actions), (State::Ripping, vec![Action::WaitForDisc]));
    h.insert("tok0", "disc-b");
    h.wait("disc-b scanning", |h| h.steps().calls().len() == 5);
    assert_eq!(h.steps().calls(), ["RunScan", "Plan", "CheckSpace", "RipTitle", "RunScan"]);
    assert_eq!(h.job_ids().len(), 2);
}

#[test]
fn reinserting_routes_media_arrived_and_rips_again() {
    let mut script = disc_phase();
    script.insert(3, ("RipTitle", StepScript::Hang));
    script.push(probe_fails());
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("ripping", |h| h.steps().calls().last().map(String::as_str) == Some("RipTitle"));
    h.remove("tok0");
    h.wait("waiting for the disc", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaRemoved));
    h.insert("tok0", "disc-a");
    h.wait("Ejected", |h| reached(h, &a, "Ejected"));
    let arrived = h.transitions(&a).into_iter().find(|line| line.event == Some(Event::MediaArrived)).unwrap();
    assert_eq!((arrived.new, arrived.actions), (State::Ripping, vec![Action::EmptyTitleDirectory, Action::RipTitle]));
    assert_eq!(
        h.steps().calls()[..8],
        ["RunScan", "Plan", "CheckSpace", "RipTitle", "EmptyTitleDirectory", "RipTitle", "VerifyFile", "Eject"]
    );
    assert_eq!(h.job_ids(), vec![a]);
}

#[test]
fn a_waiting_jobs_disc_is_only_noted_and_takes_no_token() {
    let script = vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", ok(Event::PlanDone { mode: Mode::Direct })),
        ("CheckSpace", ok(Event::SpaceShort)),
        ("RunScan", StepScript::Hang),
    ];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("AwaitingSpace", |h| h.state_of(&a) == "AwaitingSpace");
    h.remove("tok0");
    h.settle();
    h.insert("tok0", "disc-a");
    h.settle();
    let lines = h.transitions(&a);
    assert!(lines.iter().all(|line| line.event != Some(Event::MediaRemoved) && line.event != Some(Event::MediaArrived)));
    assert_eq!(h.drives_json()["drives"]["tok0"]["handled"], json!(true));
    h.insert("tok1", "disc-b");
    h.wait("disc-b scanning", |h| h.steps().calls().len() == 4);
    assert_eq!(h.transitions(&a).len(), lines.len());
}

#[test]
fn a_media_read_error_jobs_reinserted_disc_gets_media_arrived() {
    let script = vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", ok(Event::PlanDone { mode: Mode::Direct })),
        ("CheckSpace", ok(Event::SpaceOk)),
        ("RipTitle", ok(Event::TitleRipFailed { failure: failure(FailureClass::MediaReadError) })),
        ("RipTitle", StepScript::Hang),
    ];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("Failed", |h| h.state_of(&a) == "Failed");
    assert_eq!(h.record(&a).state, State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) });
    h.remove("tok0");
    h.insert("tok1", "disc-a");
    h.wait("MediaArrived", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaArrived));
    let last = h.transitions(&a).pop().unwrap();
    assert_eq!(last.new, State::Ripping);
    assert_eq!(
        last.actions,
        vec![Action::EmptyTitleDirectory, Action::RipTitle, Action::Notify { event: NotifyEvent::Resumed }]
    );
    assert_eq!(h.record(&a).drive, "tok1");
}

#[test]
fn drives_json_records_fingerprint_and_handled_at_arrival_removal_and_queue_change() {
    let h = Harness::new_scripted(vec![("RunScan", StepScript::Hang), ("RunScan", StepScript::Hang)], json!({}));
    let (fa, fb) = (h.fingerprint("disc-a"), h.fingerprint("disc-b"));
    h.insert("tok0", "disc-a");
    h.wait("a routed", |h| h.drives_json()["drives"]["tok0"] == json!({"fingerprint": fa, "handled": true}));
    h.insert("tok1", "disc-b");
    h.wait("b queued", |h| h.drives_json()["drives"]["tok1"] == json!({"fingerprint": fb, "handled": false}));
    h.remove("tok0");
    h.wait("b taken", |h| h.drives_json()["drives"]["tok1"] == json!({"fingerprint": fb, "handled": true}));
    let drives = h.drives_json();
    assert_eq!(drives["format"], json!("lazymkv drives v1"));
    assert_eq!(drives["drives"]["tok0"], json!({"fingerprint": null, "handled": false}));
    assert_eq!(drives["drive_incapable"], json!([]));
    h.remove("tok1");
    h.wait("tok1 empty", |h| h.drives_json()["drives"]["tok1"] == json!({"fingerprint": null, "handled": false}));
}

#[test]
fn an_unreadable_volume_sends_failed_with_a_null_job_id() {
    let h = Harness::new_scripted(vec![], json!({}));
    let root = h.data().parent().unwrap().join("volumes/blank");
    std::fs::create_dir_all(root.join("BDMV")).unwrap();
    std::fs::write(root.join("BDMV/index.bdmv"), b"INDX0200").unwrap();
    h.insert_root("tok0", &root);
    h.wait("failed", |h| !h.notifications().is_empty());
    h.settle();
    let sent = h.notifications();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].event, NotifyEvent::Failed { class: FailureClass::Unknown });
    assert_eq!((sent[0].job_id.clone(), sent[0].fingerprint.clone()), (None, None));
    assert_eq!(sent[0].drive.as_deref(), Some("tok0"));
    assert_eq!(sent[0].message, "The disc in drive tok0: this is no Blu-ray or DVD movie disc, so I leave it alone.");
    assert!(h.engine_log().contains(
        "tok0: the disc's fingerprint could not be computed: the volume holds no BDMV/STREAM or VIDEO_TS files"));
    assert_eq!(std::fs::read_dir(h.data().join("jobs")).map(|d| d.count()).unwrap_or(0), 0);
    assert!(h.ejector().calls().is_empty(), "the disc stays in (design part 5.4 step 2)");
}

/// Review Focus 5. A regular file stands for the volume root, so the walk fails as it does when the disc is pulled
/// mid-walk; the removal that follows finds no arrival left to cancel, and nothing else is sent.
#[test]
fn a_disc_removed_during_its_fingerprint_walk_sends_one_failed_with_a_null_job_id_and_makes_no_job() {
    let h = Harness::new_scripted(vec![], json!({}));
    let pulled = h.data().parent().unwrap().join("volumes/pulled");
    std::fs::create_dir_all(pulled.parent().unwrap()).unwrap();
    std::fs::write(&pulled, b"the volume is gone").unwrap();
    h.insert_root("tok0", &pulled);
    h.remove("tok0");
    h.wait("failed", |h| !h.notifications().is_empty());
    h.settle();
    let sent = h.notifications();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].event.clone(), sent[0].job_id.clone()), (NotifyEvent::Failed { class: FailureClass::Unknown }, None));
    assert_eq!(h.engine_log().matches("tok0: the disc's fingerprint could not be computed: ").count(), 1);
    // The message ends with the sentence that engine.log has.
    let log = h.engine_log();
    let logged = log.lines().find_map(|line| line.split_once("tok0: ")).expect("the walk's line").1;
    let told = "The disc in drive tok0: I could not read its list of files. Take it out, clean it and put it in again.";
    assert_eq!(sent[0].message, format!("{told} Details: {logged}"));
    assert_eq!(std::fs::read_dir(h.data().join("jobs")).map(|d| d.count()).unwrap_or(0), 0);
    assert_eq!(h.drives_json()["drives"]["tok0"], json!({"fingerprint": null, "handled": false}));
    assert!(h.ejector().calls().is_empty(), "the disc stays in (design part 5.4 step 2)");
}

#[test]
fn a_volume_that_never_appears_fails_after_drive_ready_timeout_s() {
    let h = Harness::new_scripted(vec![], json!({}));
    let missing = h.data().parent().unwrap().join("volumes/never-mounted");
    h.insert_root("tok0", &missing);
    h.wait("failed", |h| !h.notifications().is_empty());
    h.settle();
    let sent = h.notifications();
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].event.clone(), sent[0].job_id.clone()), (NotifyEvent::Failed { class: FailureClass::Unknown }, None));
    assert_eq!(h.engine_log().matches("tok0: the volume did not appear within drive_ready_timeout_s (1 s)").count(), 1);
    assert_eq!(
        sent[0].message,
        "The disc in drive tok0: the drive shows no files on it. Take it out, clean it and put it in again. Details: \
         the volume did not appear within drive_ready_timeout_s (1 s)"
    );
    assert_eq!(std::fs::read_dir(h.data().join("jobs")).map(|d| d.count()).unwrap_or(0), 0);
    assert!(h.ejector().calls().is_empty());
}

/// A hold's message says that a library folder is gone only when the job's folder.json says so. One that is not there
/// or does not read says nothing, so the message is the one for a folder that was found.
#[test]
fn a_folder_json_that_does_not_read_names_no_folder_as_gone() {
    use lazymkv_core::testsupport::Scratch;
    let s = Scratch::new("picked-folder-gone");
    let asked = json!({"format": "lazymkv folder v1", "identity": {"kind": "movie", "id": 900001}, "open": true});
    let mut gone = asked.clone();
    gone["gone"] = json!("Synthetic Movie (2001)");
    assert!(!picked_folder_gone(&s.0), "no folder.json");
    for (text, expected) in [(asked.to_string(), false), (gone.to_string(), true), ("{".to_string(), false)] {
        std::fs::write(s.0.join("folder.json"), &text).unwrap();
        assert_eq!(picked_folder_gone(&s.0), expected, "{text}");
    }
}

/// KP3-R15: a job whose own settings.json is gone or does not read has the installation's answers; one that reads has
/// its own, by the rules from before the choices when it holds none.
#[test]
fn job_settings_follow_the_installation_when_a_job_s_own_do_not_read() {
    use lazymkv_core::keep::{todays_answers, Answers, Keep, KeepOrLeave};
    use lazymkv_core::testsupport::Scratch;
    let s = Scratch::new("job-settings");
    let store = Store::new(s.0.clone(), Arc::new(|| 7), None);
    let job = s.0.join("jobs").join("a-1");
    fs::create_dir_all(&job).unwrap();
    let answered = Keep { commentaries: Some(KeepOrLeave::Keep), ..todays_answers() };
    let open = Keep { cuts: None, ..todays_answers() };
    let sentence = "not every question on what to keep is answered: cuts. Answer them with lazymkvctl keep ask";
    for (keep, answers) in [(answered.clone(), Ok(answered.answers().unwrap())), (open, Err(sentence.to_string()))] {
        store.write_settings(&Settings { keep: Some(keep), ..Settings::default() }).unwrap();
        for own in [None, Some("{")] {
            let _ = fs::remove_file(job.join("settings.json"));
            if let Some(text) = own {
                fs::write(job.join("settings.json"), text).unwrap();
            }
            assert_eq!(job_settings(&store, &job).answers(), answers, "{own:?}");
        }
        fs::write(job.join("settings.json"), r#"{"prefer_most_channels": false}"#).unwrap();
        let own = Settings { prefer_most_channels: Some(false), ..Settings::default() };
        assert_eq!(job_settings(&store, &job), own);
        assert_eq!(own.answers(), Ok(Answers::before_choices(&own)));
    }
}

#[test]
fn no_job_starts_while_settings_have_a_problem_or_staging_root_is_unset() {
    let h = Harness::new_scripted(vec![], json!({"staging_root": null}));
    h.insert("tok0", "disc-a");
    h.wait("refused", |h| h.engine_log().contains("tok0: no job starts: staging_root is unset"));
    assert!(h.job_ids().is_empty());
    let h = Harness::new_scripted(vec![], json!({"keep_tuning_evidence": true, "tuning_root": null}));
    h.insert("tok0", "disc-a");
    h.wait("refused", |h| h.engine_log().contains("tok0: no job starts: the settings have a problem: tuning_root"));
    assert!(h.job_ids().is_empty());
    assert_eq!(h.drives_json()["drives"]["tok0"]["handled"], json!(false));
}

#[test]
fn keep_awake_is_held_while_any_job_is_active() {
    let mut script = disc_phase();
    script.insert(3, ("RipTitle", StepScript::Hang));
    script.push(probe_fails());
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("ripping", |h| h.steps().calls().last().map(String::as_str) == Some("RipTitle"));
    assert_eq!(h.awake().holders(), 1);
    h.remove("tok0");
    h.wait("waiting for the disc", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaRemoved));
    h.settle();
    assert_eq!(h.awake().holders(), 0);
    h.insert("tok0", "disc-a");
    h.wait("Ejected", |h| reached(h, &a, "Ejected"));
    h.settle();
    assert_eq!(h.awake().holders(), 0);
}

#[test]
fn each_transition_is_persisted_before_its_actions_run() {
    let mut script = disc_phase();
    script.push(probe_fails());
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("Ejected", |h| reached(h, &a, "Ejected"));
    h.settle();
    let lines = h.transitions(&a);
    let seen = h.steps().seen();
    let first: Vec<&str> = seen.iter().take(6).map(|call| call.action.as_str()).collect();
    assert_eq!(first, ["RunScan", "Plan", "CheckSpace", "RipTitle", "VerifyFile", "Eject"]);
    for call in seen {
        let line = &lines[call.lines - 1];
        assert_eq!(call.state, line.new.as_str(), "{}", call.action);
        let tags: Vec<String> = line.actions.iter().map(|a| serde_json::to_value(a).unwrap()["action"].as_str().unwrap().to_string()).collect();
        assert!(tags.contains(&call.action), "{} not in the persisted line's actions {tags:?}", call.action);
    }
}

#[test]
fn posted_edits_and_events_are_taken_once_in_order() {
    let h = Harness::new_scripted(disc_phase(), json!({}));
    h.insert("tok0", "disc-a");
    h.run_until("Planned");
    let mut record = h.record(&id_of(&h, "disc-a"));
    let outbox = Outbox::default();
    outbox.edit("a-1", |record| record.message = Some("one".into()));
    outbox.edit("a-1", |record| record.message = Some(format!("{} then two", record.message.take().unwrap_or_default())));
    let java = Event::ToolMissing { tool: lazymkv_core::job::Tool::Java };
    outbox.feed_first("a-1", java.clone());
    outbox.feed_first("a-1", Event::ShareLost);
    let posted = outbox.take("a-1");
    assert_eq!(posted.first, vec![java, Event::ShareLost]);
    for edit in posted.edits {
        edit(&mut record);
    }
    assert_eq!(record.message.as_deref(), Some("one then two"));
    let again = outbox.take("a-1");
    assert!(again.edits.is_empty() && again.first.is_empty());
    // A step posts nothing once it is cancelled.
    let cancel = CancelToken::default();
    assert!(outbox.edit_unless(&cancel, "a-1", |record| record.message = None));
    assert_eq!(outbox.take("a-1").edits.len(), 1);
    cancel.cancel();
    assert!(!outbox.edit_unless(&cancel, "a-1", |record| record.message = None));
    assert!(outbox.take("a-1").edits.is_empty());
}

#[test]
fn run_until_stops_before_the_states_actions_run() {
    let h = Harness::new_scripted(disc_phase(), json!({}));
    h.insert("tok0", "disc-a");
    h.run_until("Planned");
    let a = id_of(&h, "disc-a");
    let last = h.transitions(&a).pop().unwrap();
    assert_eq!((last.new, last.actions), (State::Planned { mode: Mode::Direct }, vec![Action::CheckSpace]));
    assert_eq!(h.record(&a).state, State::Planned { mode: Mode::Direct });
    assert_eq!(h.steps().calls(), ["RunScan", "Plan"]);
    h.settle();
    assert_eq!(h.steps().calls(), ["RunScan", "Plan"], "the stopped engine ran CheckSpace");
}

#[test]
fn restart_keeps_the_data_folder_and_the_drive_script() {
    let mut script = disc_phase();
    script[3] = ("RipTitle", StepScript::Hang);
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    h.run_until("Planned");
    let a = id_of(&h, "disc-a");
    let before = h.transitions(&a);
    h.restart();
    h.settle();
    assert_eq!(h.job_ids(), vec![a.clone()]);
    assert_eq!(h.transitions(&a)[..before.len()], before[..]);
    assert_eq!(h.drives_json()["drives"]["tok0"]["fingerprint"], json!(h.fingerprint("disc-a")));
    assert_eq!(h.steps().calls()[..2], ["RunScan", "Plan"]);
}

#[test]
fn the_engine_logs_its_start_and_stop() {
    let h = Harness::new_scripted(vec![], json!({}));
    let started = format!("engine started (lazymkv {})", lazymkv_core::VERSION);
    h.wait("started", |h| h.engine_log().contains(&started));
    h.restart();
    h.wait("started again", |h| h.engine_log().matches(&started).count() == 2);
    assert_eq!(h.engine_log().matches("engine stopped").count(), 1);
}

/// A step that panics fails its job as Unknown with the panic's text (design part 5.2; ruling at the final review),
/// writes its job.log and engine.log lines and gives the disc-phase token back, so the engine still stops and a later
/// disc still starts.
#[test]
fn a_panicking_step_fails_its_job_and_gives_the_token_back() {
    let script = vec![("RunScan", StepScript::Panic("scripted panic")), ("RunScan", StepScript::Hang)];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    // The store writes state.json before the transitions line, so the wait is on the line the test reads.
    h.wait("Failed", |h| reached(h, &a, "Failed"));
    let record = h.record(&a);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Fingerprinted) });
    assert_eq!(record.message.as_deref(), Some("the step panicked: scripted panic"));
    assert!(matches!(h.transitions(&a).pop().unwrap().event, Some(Event::ScanFailed { .. })));
    let job_log = std::fs::read_to_string(h.job_dir(&a).join("job.log")).unwrap_or_default();
    assert!(job_log.contains("RunScan returned no event: the step panicked: scripted panic"), "{job_log}");
    assert!(h.engine_log().contains(&format!("{a}: the step panicked: scripted panic")), "{}", h.engine_log());
    h.wait("the failed notification", |h| {
        h.notifications().iter().any(|n| n.event == NotifyEvent::Failed { class: FailureClass::Unknown })
    });
    h.settle();
    assert_eq!(h.awake().holders(), 0);
    h.insert("tok1", "disc-b");
    h.wait("disc-b scanning", |h| h.steps().calls() == ["RunScan", "RunScan"]);
    h.restart();
    h.settle();
    assert_eq!(h.job_ids().len(), 2);
}

/// Design part 5.3 ("After any kill the engine waits 10 s before the next `makemkvcon` call"; ruling at the final
/// review): a disc pulled mid-rip has its rip killed, and the token passes to the next disc only once that stale step
/// has reported, after its pause, so the next disc's first `makemkvcon` never starts beside the killed one.
#[test]
fn a_pulled_discs_killed_step_holds_the_token_until_it_reports() {
    let pause = Duration::from_secs(3);
    let mut script = disc_phase();
    script[3] = ("RipTitle", StepScript::After(pause, StepResult { event: Some(Event::TitleRipped), message: None }));
    script.push(("RunScan", StepScript::Hang));
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("ripping", |h| h.steps().calls().last().map(String::as_str) == Some("RipTitle"));
    let ripping = Instant::now();
    h.insert("tok1", "disc-b");
    let b = h.fingerprint("disc-b");
    h.wait("disc-b queued", |h| h.drives_json()["drives"]["tok1"]["fingerprint"] == json!(b));
    h.remove("tok0");
    h.wait("MediaRemoved", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaRemoved));
    thread::sleep(Duration::from_millis(300));
    assert!(ripping.elapsed() < pause, "the test took too long to see the removal: {:?}", ripping.elapsed());
    assert_eq!(h.drives_json()["drives"]["tok1"]["handled"], json!(false), "disc-b was routed beside the killed rip");
    assert_eq!(h.steps().calls().len(), 4, "{:?}", h.steps().calls());
    h.wait("disc-b scanning", |h| h.steps().calls().len() == 5);
    assert!(ripping.elapsed() >= pause - Duration::from_millis(200), "disc-b started after {:?}", ripping.elapsed());
    assert_eq!(h.steps().calls(), ["RunScan", "Plan", "CheckSpace", "RipTitle", "RunScan"]);
    assert!(h.transitions(&a).iter().all(|line| line.event != Some(Event::TitleRipped)), "the stale result was fed");
}

/// The final review's re-review (N2): a step that returns no event gives the token back although a pulled disc's
/// stale step of the same job is still listed; only a step of the job's current generation keeps it.
#[test]
fn a_no_event_step_gives_the_token_back_beside_a_stale_step_of_its_job() {
    let planned = StepResult { event: Some(Event::PlanDone { mode: Mode::Direct }), message: None };
    let script = vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", StepScript::After(Duration::from_secs(3), planned)), // stale once disc-a is pulled
        ("RunScan", StepScript::Hang),                                  // disc-b
    ];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("planning", |h| h.steps().calls() == ["RunScan", "Plan"]);
    let planning = Instant::now();
    h.remove("tok0");
    h.wait("MediaRemoved", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaRemoved));
    h.insert("tok0", "disc-a");
    // The second Plan has no scripted result, so it returns no event while the first still runs.
    h.wait("planning again", |h| h.steps().calls() == ["RunScan", "Plan", "Plan"]);
    h.wait("the no-event line", |h| {
        std::fs::read_to_string(h.job_dir(&a).join("job.log")).unwrap_or_default().contains("Plan returned no event")
    });
    assert!(planning.elapsed() < Duration::from_secs(3), "the stale Plan ended first: {:?}", planning.elapsed());
    h.insert("tok1", "disc-b");
    h.wait("disc-b scanning", |h| h.steps().calls().len() == 4);
    assert_eq!(h.steps().calls(), ["RunScan", "Plan", "Plan", "RunScan"]);
}

/// KP6-R7: a cancel among the extras ends in Filed with what the filing posted about the movie. While a stale step of
/// the job is still listed, nothing that was posted is taken, so the job is not said to be filed: the cancel counts as
/// for any step.
#[test]
fn a_cancelled_filing_beside_a_stale_step_is_not_filed() {
    let stale = Duration::from_secs(5) * ci_factor();
    for beside in [false, true] {
        let planned = StepResult { event: Some(Event::PlanDone { mode: Mode::Direct }), message: None };
        let mut script = disc_phase();
        if beside {
            script.insert(1, ("Plan", StepScript::After(stale, planned))); // stale once the disc is pulled
        }
        let decided =
            Event::DecisionDone { disposition: Disposition::AutoFile, reasons: vec![], has_path: true };
        let filed = StepResult { event: Some(Event::FileDone), message: None };
        script.extend([
            ("Probe", ok(Event::ProbeDone)),
            ("ExtractSubtitleEvidence", StepScript::Result(StepResult { event: None, message: None })),
            ("Decide", ok(decided)),
            ("CheckSpace", ok(Event::SpaceOk)),
            ("Remux", ok(Event::RemuxDone)),
            ("VerifyFile", ok(Event::FileVerified)),
            ("File", StepScript::Reporting(Duration::from_secs(60), filed)), // ends in FileDone when it is cancelled
        ]);
        let h = Harness::new_scripted(script, json!({}));
        h.insert("tok0", "disc-a");
        h.run_until("Scanned");
        let id = id_of(&h, "disc-a");
        let mut record = h.record(&id);
        record.plan = Some(crate::space::tests::plan_with_an_extra());
        fs::write(h.job_dir(&id).join("state.json"), serde_json::to_string(&record).unwrap()).unwrap();
        h.restart();
        let running = |h: &Harness, tag: &str| h.steps().calls().last().map(String::as_str) == Some(tag);
        let started = Instant::now();
        if beside {
            h.wait("planning", |h| running(h, "Plan"));
            h.remove("tok0");
            h.wait("MediaRemoved", |h| h.transitions(&id).last().unwrap().event == Some(Event::MediaRemoved));
            h.insert("tok0", "disc-a");
        }
        h.wait("filing", |h| running(h, "File"));
        let answer = request(&h, "cancel", json!({"job": id}));
        assert!(!beside || started.elapsed() < stale, "the stale Plan ended first: {:?}", started.elapsed());
        assert_eq!(answer["type"], "ok", "{answer}");
        let state = h.record(&id).state;
        assert_eq!(state == State::Filed, !beside, "{state:?}");
    }
}

/// R22.7: only a job that waits for its disc gets MediaArrived (design part 5.4 step 3), so a second arrival of a disc
/// that is already in a drive feeds nothing and starts no second rip.
#[test]
fn a_second_arrival_of_a_present_disc_feeds_nothing() {
    let mut script = disc_phase();
    script[3] = ("RipTitle", StepScript::Hang);
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("ripping", |h| h.steps().calls().last().map(String::as_str) == Some("RipTitle"));
    h.insert("tok1", "disc-a");
    h.wait("tok1 handled", |h| h.drives_json()["drives"]["tok1"]["handled"] == json!(true));
    h.settle();
    assert_eq!(h.steps().calls().iter().filter(|call| *call == "RipTitle").count(), 1, "{:?}", h.steps().calls());
    assert!(h.transitions(&a).iter().all(|line| line.event != Some(Event::MediaArrived)));
    assert_eq!(h.drives_json()["drives"]["tok1"], json!({"fingerprint": h.fingerprint("disc-a"), "handled": true}));
    assert!(h.engine_log().contains(&format!("tok1: the disc of job {a} is already in tok0")), "{}", h.engine_log());
    assert_eq!(h.record(&a).drive, "tok0");
}

/// R29.c2a: a transition is persisted before its actions run, so a StartTimer timer can start just after a test sees
/// the state; `fire_timers` waits for it instead of firing nothing.
#[test]
fn fire_timers_waits_for_a_timer_that_starts_after_it_is_called() {
    use crate::Timers;
    let h = Harness::new_scripted(Vec::new(), json!({}));
    let fired = Arc::new(AtomicBool::new(false));
    let timers = h.timers();
    thread::scope(|scope| {
        let fired = Arc::clone(&fired);
        scope.spawn(move || {
            thread::sleep(Duration::from_millis(200));
            timers.start(60, Box::new(move || fired.store(true, Ordering::SeqCst)));
        });
        h.fire_timers();
    });
    assert!(fired.load(Ordering::SeqCst));
    assert!(h.timers().pending().is_empty());
}

/// R29.c2a: with no timer to fire, `fire_timers` says so instead of returning as if it had fired one.
#[test]
#[should_panic(expected = "fire_timers: no timer became pending within")]
fn fire_timers_panics_when_no_timer_becomes_pending() {
    let h = Harness::new_scripted(Vec::new(), json!({}));
    h.fire_timers_within(Duration::from_millis(200));
}

/// Review round 1 (V11, RR1-12): a CheckSpace that panics in Planned, whose state takes no failure row, still feeds
/// ShareLost: the job waits for the share with the panic's text and gives the disc-phase token back.
#[test]
fn a_panicking_space_check_before_the_rip_waits_for_the_share_and_gives_the_token_back() {
    let script = vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", ok(Event::PlanDone { mode: Mode::Direct })),
        ("CheckSpace", StepScript::Panic("scripted space check panic")),
        ("RunScan", StepScript::Hang),
    ];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("AwaitingShare", |h| h.state_of(&a) == "AwaitingShare");
    let record = h.record(&a);
    assert_eq!(record.state, State::AwaitingShare { return_to: Box::new(State::Planned { mode: Mode::Direct }) });
    assert_eq!(record.message.as_deref(), Some("the step panicked: scripted space check panic"));
    let job_log = std::fs::read_to_string(h.job_dir(&a).join("job.log")).unwrap_or_default();
    let no_event = "CheckSpace returned no event: the step panicked: scripted space check panic";
    assert!(job_log.contains(no_event), "{job_log}");
    let share = NotifyEvent::Waiting { reason: WaitReason::Share };
    h.wait("the waiting notification", |h| h.notifications().iter().any(|n| n.event == share));
    let waiting = h.notifications().into_iter().find(|n| n.event == share).unwrap();
    assert_eq!(
        waiting.message,
        "The disc \"DISC-A\": I cannot reach the network share or write to it. Check that the storage is on. I try \
         again by myself. \
         Details: the step panicked: scripted space check panic"
    );
    h.insert("tok1", "disc-b");
    h.wait("disc-b scanning", |h| h.steps().calls().len() == 4);
    assert_eq!(h.steps().calls(), ["RunScan", "Plan", "CheckSpace", "RunScan"]);
}

/// Disc-a scanned in tok0 and waiting in AwaitingNetwork, then pulled and inserted in tok1, where the waiting job only
/// has it noted (design part 5.4 step 3): no MediaRemoved and no MediaArrived is fed.
fn moved_while_waiting() -> (Harness, String) {
    let script = vec![("RunScan", ok(Event::ScanDone)), ("Plan", ok(Event::NetworkNeeded)), ("Plan", StepScript::Hang)];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("AwaitingNetwork", |h| h.state_of(&a) == "AwaitingNetwork");
    h.remove("tok0");
    h.wait("tok0 emptied", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
    let fingerprint = h.fingerprint("disc-a");
    h.insert("tok1", "disc-a");
    h.wait("tok1 noted", |h| h.drives_json()["drives"]["tok1"] == json!({"fingerprint": fingerprint, "handled": true}));
    let lines = h.transitions(&a);
    let disc_event = |event: &Option<Event>| matches!(event, Some(Event::MediaRemoved | Event::MediaArrived));
    assert!(!lines.iter().any(|line| disc_event(&line.event)), "{lines:?}");
    (h, a)
}

/// The persisted line of `id`'s first transition with `event`, once there is one.
fn line_of(h: &Harness, id: &str, event: &Event) -> Transition {
    h.wait("the transition", |h| h.transitions(id).iter().any(|line| line.event.as_ref() == Some(event)));
    h.transitions(id).into_iter().find(|line| line.event.as_ref() == Some(event)).unwrap()
}

/// Review round 1 (V2): a waiting job whose disc is noted in another drive takes that drive as its record's drive, so
/// its return lists, scans and ejects the drive the disc is in.
#[test]
fn a_waiting_jobs_disc_moved_to_another_drive_becomes_its_records_drive() {
    let (h, a) = moved_while_waiting();
    h.fire_timers();
    let back = line_of(&h, &a, &Event::NetworkRetry);
    let resumed = vec![Action::Plan, Action::Notify { event: NotifyEvent::Resumed }];
    assert_eq!((back.new, back.actions), (State::Scanned, resumed));
    assert_eq!(h.record(&a).drive, "tok1");
    h.wait("planning again", |h| h.steps().calls() == ["RunScan", "Plan", "Plan"]);
}

/// Review round 1 (V2): at a restart, a waiting job that returns to the disc phase takes the drive its disc is in as
/// its record's drive, written with its EngineRestart line, although the drive is noted rather than an arrival.
#[test]
fn a_restart_makes_a_waiting_jobs_moved_disc_drive_its_records_drive() {
    let (h, a) = moved_while_waiting();
    h.restart();
    let restarted = line_of(&h, &a, &Event::EngineRestart { disc_present: true });
    assert_eq!(restarted.new, State::AwaitingNetwork { return_to: Box::new(State::Scanned) });
    assert_eq!(h.record(&a).drive, "tok1");
    h.fire_timers();
    let back = line_of(&h, &a, &Event::NetworkRetry);
    assert_eq!(back.new, State::Scanned);
    assert_eq!(h.record(&a).drive, "tok1");
}

/// One IPC connection: its lines, read on a helper thread so that no test waits for ever, and its writer, which holds
/// the connection open.
struct Peer {
    lines: Receiver<String>,
    writer: Box<dyn std::io::Write + Send>,
}

impl Peer {
    fn open(h: &Harness) -> Peer {
        use lazymkv_platform::IpcConnector;
        use std::io::BufRead;
        let stream = h.client().connect().unwrap_or_else(|_| panic!("the engine accepts the client"));
        let mut reader = stream.reader;
        let (send, lines) = channel();
        std::thread::spawn(move || loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if send.send(line).is_err() {
                        break;
                    }
                }
            }
        });
        Peer { lines, writer: stream.writer }
    }

    /// The first line `wanted` takes, the ones before it skipped. They are waited for 20 s in all, times `ci_factor`
    /// (R29.c2, R29.c5; the final review of review round 1, C4), so an engine that never answers fails the test instead
    /// of hanging the binary.
    fn until(&mut self, wanted: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let wait = Duration::from_secs(20) * crate::testkit::ci_factor();
        let deadline = Instant::now() + wait;
        loop {
            let line = match self.lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(line) => line,
                Err(RecvTimeoutError::Disconnected) => panic!("the engine closed the connection"),
                Err(RecvTimeoutError::Timeout) => panic!("no such line from the engine within {wait:?}"),
            };
            let value: serde_json::Value = serde_json::from_str(&line).unwrap();
            if wanted(&value) {
                return value;
            }
        }
    }

    /// The payload of the next snapshot or `overview` that is `done`.
    fn overview(&mut self, done: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let shown = |line: &serde_json::Value| line["type"] == json!("snapshot") || line["type"] == json!("overview");
        self.until(|line| shown(line) && done(&line["payload"]))["payload"].take()
    }

    /// The job `id` in the snapshot of this new client.
    fn shown(&mut self, id: &str) -> serde_json::Value {
        let snapshot = self.until(|line| line["type"] == json!("snapshot"));
        let jobs = snapshot["payload"]["jobs"].as_array().unwrap();
        jobs.iter().find(|job| job["id"] == json!(id)).cloned().unwrap_or_else(|| panic!("no {id} in {snapshot}"))
    }

    /// The updates of the job `id` up to the first one that `last` takes.
    fn updates(&mut self, id: &str, last: impl Fn(&serde_json::Value) -> bool) -> Vec<serde_json::Value> {
        let is_update =
            |line: &serde_json::Value| line["type"] == json!("job_update") && line["payload"]["id"] == json!(id);
        let mut seen = Vec::new();
        loop {
            seen.push(self.until(is_update)["payload"].take());
            if seen.last().is_some_and(&last) {
                return seen;
            }
        }
    }

    /// Waits until the engine shows the drives as `expected` (`drives_in`).
    fn until_drives(&mut self, expected: &[&str]) {
        self.overview(|overview| drives_in(overview) == expected);
    }
}

/// Each drive of an overview or a snapshot as "<drive> <state>[ <label>]", in its order.
fn drives_in(overview: &serde_json::Value) -> Vec<String> {
    let words = |drive: &serde_json::Value| {
        let words = ["drive", "state", "label"].map(|key| drive[key].as_str().map(str::to_string));
        words.into_iter().flatten().collect::<Vec<_>>().join(" ")
    };
    overview["drives"].as_array().expect("the overview has drives").iter().map(words).collect()
}

/// The drives as a client that connects now is shown them.
fn drives_now(h: &Harness) -> Vec<String> {
    drives_in(&Peer::open(h).overview(|_| true))
}

/// Sends one request over a new IPC connection and returns its reply, skipping the snapshot and pushes before it
/// (`Peer::until`).
fn request(h: &Harness, kind: &str, payload: serde_json::Value) -> serde_json::Value {
    let mut peer = Peer::open(h);
    let line = json!({"v": 1, "type": kind, "id": 1, "payload": payload});
    peer.writer.write_all(format!("{line}\n").as_bytes()).unwrap();
    peer.writer.flush().unwrap();
    peer.until(|reply| reply["id"] == json!(1))
}

/// Review round 1 (V1): a rip result whose transition cannot be persisted feeds the state's failure row, persisted as
/// usual, so the job fails as Unknown and the disc-phase token passes to the next disc; its Retry waits for the token.
#[test]
fn a_rip_result_that_cannot_be_persisted_fails_the_job_and_gives_the_token_back() {
    let mut script = disc_phase();
    script.truncate(4); // RunScan, Plan, CheckSpace, then a RipTitle whose TitleRipped is refused
    script.push(("RunScan", StepScript::Hang)); // disc-b holds the token
    script.push(("RipTitle", StepScript::Hang)); // disc-a's retry
    let h = Harness::new_scripted(script, json!({}));
    h.refuse_persists(|_, transition| transition.event == Some(Event::TitleRipped));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    // The store writes state.json before the transitions line, so the wait is on the line the test reads.
    h.wait("Failed", |h| reached(h, &a, "Failed"));
    let record = h.record(&a);
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) });
    let message = "the TitleRipped transition into Ripping could not be persisted: refused by the test";
    assert_eq!(record.message.as_deref(), Some(message));
    let lines = h.transitions(&a);
    assert!(matches!(lines.last().unwrap().event, Some(Event::TitleRipFailed { .. })), "{lines:?}");
    assert!(lines.iter().all(|line| line.event != Some(Event::TitleRipped)), "{lines:?}");
    let refused = format!("{a}: the transition into Ripping could not be persisted, so none of its actions ran");
    assert!(h.engine_log().contains(&refused), "{}", h.engine_log());
    h.insert("tok1", "disc-b");
    h.wait("disc-b scanning", |h| h.steps().calls().len() == 5);
    assert_eq!(request(&h, "retry", json!({"job": a}))["type"], json!("ok"));
    h.settle();
    let retried = h.transitions(&a).iter().any(|line| line.event == Some(Event::Retry));
    assert!(!retried, "the Retry did not wait for the token");
    h.remove("tok1");
    h.wait("disc-a ripping again", |h| h.steps().calls().iter().filter(|call| *call == "RipTitle").count() == 2);
    let retried = line_of(&h, &a, &Event::Retry);
    assert_eq!((retried.new, retried.actions), (State::Ripping, vec![Action::EmptyTitleDirectory, Action::RipTitle]));
}

/// Review round 1 (V1, RR1-3): a transition whose state.json was replaced but whose transitions line could not be
/// appended counts as persisted: its actions run, and engine.log names the lost line.
#[test]
fn a_transition_whose_log_line_is_lost_still_runs_its_actions() {
    let script = vec![("RunScan", ok(Event::ScanDone)), ("Plan", StepScript::Hang)];
    let h = Harness::new_scripted(script, json!({}));
    h.lose_log_lines(|_, transition| transition.event == Some(Event::ScanDone));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("Plan called", |h| h.steps().calls() == ["RunScan", "Plan"]);
    assert_eq!(h.record(&a).state, State::Scanned);
    let lines = h.transitions(&a);
    let states: Vec<&str> = lines.iter().map(|line| line.new.as_str()).collect();
    assert_eq!(states, ["Detected", "Fingerprinted"]);
    let lost = format!("{a}: the transitions line of ScanDone into Scanned was lost: lost by the test");
    assert!(h.engine_log().contains(&lost), "{}", h.engine_log());
}

/// Review Focus 4 (ruling T33-R15): a job queued to file again, or whose rip is being checked for it, is left out of a
/// cleanup pass whatever its age, so its rip is never deleted under the re-filing; a discarded job whose copy runs is
/// left out as before, and any other job is in the pass.
#[test]
fn a_job_queued_to_file_again_is_left_out_of_a_pass() {
    assert!(left_out_of_cleanup(&State::Filed, false, true));
    assert!(!left_out_of_cleanup(&State::Filed, false, false));
    assert!(!left_out_of_cleanup(&State::Filed, true, false), "a filed job's running copy holds nothing here");
    assert!(left_out_of_cleanup(&State::Discarded, true, false));
    assert!(!left_out_of_cleanup(&State::Discarded, false, false));
    assert!(left_out_of_cleanup(&State::Discarded, false, true));
}

/// T34-E14 and the whole-branch review's B3: a request with no answer for a job whose review document cannot be built
/// is not refused, and engine.log says why the document was not built.
#[test]
fn a_request_whose_document_cannot_be_built_is_taken_and_engine_log_says_why() {
    use lazymkv_core::snapshot::DiscMeta;
    use lazymkv_core::testsupport::Scratch;
    let data = Scratch::new("kept-or-discarded-data");
    let job = Scratch::new("kept-or-discarded-job");
    let store = Store::new(data.0.clone(), Arc::new(|| 7), None);
    let meta = DiscMeta {
        volume_label: "SYNTHETIC_MOVIE".to_string(),
        format: Some("bluray".to_string()),
        fingerprint: Some("ABC".to_string()),
        disc_id: None,
        file_count: 5,
        total_bytes: 1,
        captured_unix: 7,
    };
    let record = new_record("abc-1", &meta, "tok0", 7);
    let facts = DocFacts {
        settings: Settings::default(),
        with: ReviewWith::default(),
        tmdb: None,
        sessions: Vec::new(),
        session_order: Vec::new(),
    };
    assert_eq!(kept_or_discarded(&store, &record, &job.0, &facts), Ok(()));
    let missing = fs::read(job.0.join("scan.txt")).unwrap_err();
    let line = format!(
        "abc-1: the review document could not be built to check the request: {}: {missing}",
        job.0.join("scan.txt").display()
    );
    let log = fs::read_to_string(data.0.join("engine.log")).unwrap();
    assert_eq!(log.lines().filter(|logged| logged.ends_with(&line)).count(), 1, "{log}");
}

/// A film of one title with two English sound tracks, held at the disposition gate because the content rule takes the
/// second one for a commentary, and its scan: as the rules decide it for a job with `settings`.
fn held_for_a_commentary(id: &str, settings: &Settings) -> (lazymkv_core::record::JobRecord, String) {
    use lazymkv_core::audio::rule::Verdict;
    use lazymkv_core::decision::{decide, DecisionInputs};
    use lazymkv_core::lookup::LookupInputs;
    use lazymkv_core::plan::{plan, PlanInputs};
    use lazymkv_core::testsupport::scan_text;
    use lazymkv_core::tracks::audio::AudioFacts;
    use lazymkv_core::tracks::subtitle::SubtitleFacts;
    let video: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (19, "1920x1080")];
    let surround: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "640 Kb/s"), (14, "6")];
    let stereo: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "192 Kb/s"), (14, "2")];
    let attrs: &[(u32, &str)] = &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), (16, "00801.mpls"), (26, "1")];
    let scan = scan_text(&[(1, "Blu-ray disc")], &[(0, attrs, &[(0, video), (1, surround), (2, stereo)])]);
    let typed = disc(&parse(&scan)).unwrap();
    let library = Default::default();
    let planned = plan(&PlanInputs {
        disc: &typed,
        fingerprint: None,
        disc_id: None,
        lookups: LookupInputs::default(),
        remembered: None,
        overrides: None,
        earlier: None,
        sessions: &[],
        library: &library,
        settings,
    });
    let planned = planned.unwrap();
    let decision = decide(&DecisionInputs {
        plan: &planned,
        disc: &typed,
        planned: &planned.titles[0],
        title: typed.title(0).unwrap(),
        audio: AudioFacts {
            verdicts: BTreeMap::from([(2, Verdict::Commentary)]),
            verdict_reference: Some(1),
            ..AudioFacts::default()
        },
        subtitles: SubtitleFacts::default(),
        record: None,
        library: &library,
        rip_reviews: vec![],
        read_errors: vec![],
        overrides: None,
        remembered_differs: false,
        missing: Vec::new(),
        folder: None,
        settings,
    });
    let decision = decision.unwrap();
    assert!(decision.reviews.contains(&ReviewReason::CommentaryDetected), "{:?}", decision.reviews);
    let mut record = held_job(id, State::NeedsReview { held: Held::DispositionGate }, None).record;
    record.filed_unix = None;
    record.titles = vec![lazymkv_core::record::TitleRecord {
        key: planned.titles[0].key.clone(),
        scan_title: 0,
        rip_index: Some(0),
        attempts: 1,
        verified: true,
        verify_failures: 0,
        read_errors: vec![],
        rip_reviews: vec![],
        decision: Some(decision),
        filed: None,
        in_library: None,
        rip_started_ms: None,
        copy_index: None,
        read_failures: 0,
        left_out: None,
    }];
    record.plan = Some(planned);
    (record, scan)
}

/// The library folders plan, Task 4: the word that a request names for the folder is read against the list of the job's
/// folder.json. A request that names another film was answered on a sheet whose list the owner does not have, since it
/// reads no share: there only the word's shape is checked.
#[test]
fn a_folder_that_a_request_names_is_checked_against_the_list_or_for_its_shape() {
    use lazymkv_core::keep::todays_answers;
    use lazymkv_core::testsupport::Scratch;
    let settings = Settings { keep: Some(todays_answers()), ..Settings::default() };
    let (mut record, scan) = held_for_a_commentary("a-1", &settings);
    let film = |id| TmdbIdentity { kind: TmdbKind::Movie, id };
    let identity = &mut record.plan.as_mut().unwrap().identity;
    (identity.tmdb, identity.title) = (Some(film(900001)), Some("Synthetic Movie".to_string()));
    let job = Scratch::new("named-folder");
    fs::write(job.0.join("scan.txt"), scan).unwrap();
    let folder = json!({"format": "lazymkv folder v1", "identity": film(900001), "using": null,
                        "found": [{"name": "Synthetic Movie (2001)"}], "open": true});
    fs::write(job.0.join("folder.json"), folder.to_string()).unwrap();
    let taken = |identity: Option<TmdbIdentity>, word: &str| {
        let facts = DocFacts {
            settings: settings.clone(),
            with: ReviewWith { identity, ..ReviewWith::default() },
            tmdb: None,
            sessions: Vec::new(),
            session_order: Vec::new(),
        };
        let doc = local_doc(&record, &job.0, &facts).unwrap();
        let another = identity.map(|identity| ("identity".to_string(), format!("movie {}", identity.id)));
        let named = BTreeMap::from_iter(another.into_iter().chain([("folder".to_string(), word.to_string())]));
        let kept = asked_and_named(&doc, &settings, named.clone())?.1;
        assert_eq!(kept, named, "the words are kept as they were given");
        Ok(())
    };
    // Both refusals of the folder's word are about the folder (RF-R6).
    let not_in_list = |message: String| Err(Refusal::new(RefusalCode::FolderNotInList, message).about("folder"));
    let no_answer = |word: &str| {
        not_in_list(format!("\"{word}\" is not an answer for folder (a number from the list, or new)"))
    };
    for identity in [None, Some(film(900001))] {
        assert_eq!((taken(identity, "1"), taken(identity, "new")), (Ok(()), Ok(())));
        assert_eq!(taken(identity, "yes"), no_answer("yes"));
        let refused = "there is no folder 2 on this sheet: answer with 1 or new".to_string();
        assert_eq!(taken(identity, "2"), not_in_list(refused));
    }
    for word in ["1", "2", "new"] {
        assert_eq!(taken(Some(film(900002)), word), Ok(()), "{word}");
    }
    for word in ["0", "yes"] {
        assert_eq!(taken(Some(film(900002)), word), no_answer(word));
    }
}

/// Writes the folder of `held_for_a_commentary`'s job, whose own settings.json is `own`: a job of the next restart.
fn write_held_for_a_commentary(h: &Harness, id: &str, own: &serde_json::Value) {
    let (settings, _) = Settings::from_json(&own.to_string()).unwrap();
    let (record, scan) = held_for_a_commentary(id, &settings);
    fs::create_dir_all(h.job_dir(id)).unwrap();
    for (name, text) in [
        ("settings.json", own.to_string()),
        ("scan.txt", scan),
        ("state.json", serde_json::to_string(&record).unwrap()),
    ] {
        fs::write(h.job_dir(id).join(name), text).unwrap();
    }
}

/// KP3-E24: the user calls the one listed sound track a commentary, and the title has another one in a language not
/// chosen. The approval is refused, and says how to see that track; the sheet of all items lists it, and with "keep" on
/// it the approval is taken and recorded, and the decision is made again. No sound is in the movie's own language then,
/// so the job is held again.
#[test]
fn sound_kept_in_another_language_is_decided_again_and_the_job_is_held_again() {
    use lazymkv_core::remembered::{AudioOverride, AudioTrackOverride};
    use lazymkv_core::tracks::audio::AudioDrop;
    let again = Event::DecisionDone {
        disposition: lazymkv_core::decision::Disposition::NeedsReview,
        reasons: vec![ReviewReason::OriginalLanguageMissing],
        has_path: true,
    };
    let h = Harness::new_scripted(vec![("Decide", ok(again))], json!({}));
    let own: serde_json::Value =
        serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    write_held_for_a_commentary(&h, "a-1", &own);
    let mut record = h.record("a-1");
    let audio = &mut record.titles[0].decision.as_mut().unwrap().audio;
    audio.kept.retain(|track| track.stream == 1);
    (audio.dropped, audio.in_doubt) = (vec![(2, AudioDrop::UnwantedLanguage)], vec![1]);
    fs::write(h.job_dir("a-1").join("state.json"), serde_json::to_string(&record).unwrap()).unwrap();
    h.restart();
    let approve = |answers: &[(u32, AudioOverride)], named: serde_json::Value| {
        let audio = answers.iter().map(|(stream, action)| AudioTrackOverride {
            title: 0,
            stream: *stream,
            action: action.clone(),
        });
        let overrides = Overrides { audio: audio.collect(), ..Overrides::default() };
        let payload = json!({"job": "a-1", "action": "approve", "overrides": overrides, "named": named});
        request(&h, "review_action", payload)
    };
    let refused = approve(&[(1, AudioOverride::Commentary)], json!({"t00-00801 audio 1": "commentary"}));
    let said = "title t00-00801 would have no sound. Keep at least one of its sound tracks. To see its sound tracks in \
                other languages too: lazymkvctl review a-1 --all";
    assert_eq!((&refused["type"], &refused["payload"]["message"]), (&json!("error"), &json!(said)), "{refused}");
    assert!(!h.job_dir("a-1").join("review.json").exists());

    let listed = |all: bool| {
        let sheet = request(&h, "review", json!({"job": "a-1", "all": all}));
        let items = &sheet["payload"]["result"]["titles"][0]["items"];
        let items = items.as_array().unwrap_or_else(|| panic!("{sheet}"));
        items.iter().any(|item| item["id"] == json!("t00-00801 audio 2"))
    };
    assert_eq!([false, true].map(listed), [false, true]);
    let keep = AudioOverride::Keep { order: Some(1), default: false };
    let named = json!({"t00-00801 audio 1": "commentary", "t00-00801 audio 2": "keep"});
    let taken = approve(&[(1, AudioOverride::Commentary), (2, keep)], named.clone());
    assert_eq!(taken["type"], json!("ok"), "{taken}");
    let written = fs::read(h.job_dir("a-1").join("review.json")).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(written["reviews"][0]["named"], named, "{written}");
    assert_eq!(written["reviews"][0]["asked"], json!(["t00-00801 audio 1"]), "{written}");
    let decided_again = |h: &Harness| {
        let lines = h.transitions("a-1").into_iter();
        lines.filter(|line| matches!(line.event, Some(Event::DecisionDone { .. }))).map(|line| line.new).next()
    };
    h.wait("the decision made again", |h| decided_again(h).is_some());
    assert_eq!(decided_again(&h), Some(State::NeedsReview { held: Held::DispositionGate }));
    assert_eq!(h.steps().calls(), ["Decide"]);
}

/// KP3-R9 and KP3-R13: an approval without an answer of a job that a question holds is recorded, with the track that
/// was asked about, before the job goes on. A job from before the questions on what to keep, whose own settings.json
/// has no answers to them, records nothing.
#[test]
fn a_question_approved_as_it_stands_is_recorded() {
    let h = Harness::new_scripted(vec![("Decide", StepScript::Hang), ("Decide", StepScript::Hang)], json!({}));
    let of_the_group: serde_json::Value =
        serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    assert!(of_the_group["keep"].is_object(), "{of_the_group}");
    let mut before = of_the_group.clone();
    before.as_object_mut().unwrap().remove("keep");
    let jobs = [("a-1", &of_the_group), ("b-1", &before)];
    for (id, own) in jobs {
        write_held_for_a_commentary(&h, id, own);
    }
    h.restart();
    for (id, _) in jobs {
        let answer = request(&h, "review_action", json!({"job": id, "action": "approve"}));
        assert_eq!(answer["type"], json!("ok"), "{answer}");
    }
    let approved = |id: &str| {
        h.transitions(id).into_iter().find_map(|line| match line.event {
            Some(Event::ReviewApproved { overrides, .. }) => Some(overrides),
            _ => None,
        })
    };
    h.wait("the first job approved", |_| approved("a-1").is_some());
    assert_eq!(approved("a-1"), Some(Overrides::default()));
    let written = fs::read(h.job_dir("a-1").join("review.json")).unwrap();
    let written: serde_json::Value = serde_json::from_slice(&written).unwrap();
    let reviews = written["reviews"].as_array().unwrap();
    assert_eq!(reviews.len(), 1, "{written}");
    assert_eq!(reviews[0]["asked"], json!(["t00-00801 audio 2"]), "{written}");
    assert_eq!(reviews[0].get("named"), None, "{written}");
    assert!(!h.job_dir("b-1").join("review.json").exists());
}

/// KC-9 and KP3-R10: whichever way it is approved, a title that would have no sound is refused, nothing is written and
/// the job stays held. A job from before the questions on what to keep is approved as it was.
#[test]
fn a_title_is_not_approved_without_sound() {
    use lazymkv_core::remembered::{AudioOverride, AudioTrackOverride};
    use lazymkv_core::tracks::audio::AudioDrop;
    let h = Harness::new_scripted((0..4).map(|_| ("Decide", StepScript::Hang)).collect(), json!({}));
    let of_the_group: serde_json::Value =
        serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    let mut before = of_the_group.clone();
    before.as_object_mut().unwrap().remove("keep");
    // Of each kind one job as the rules decide it, and one whose two sound tracks are both left out.
    for (id, own, silent) in
        [("a-1", &of_the_group, false), ("a-2", &of_the_group, true), ("b-1", &before, false), ("b-2", &before, true)]
    {
        write_held_for_a_commentary(&h, id, own);
        if silent {
            let mut record = h.record(id);
            let decision = record.titles[0].decision.as_mut().unwrap();
            decision.audio.kept.clear();
            decision.audio.dropped = vec![(1, AudioDrop::UnwantedLanguage), (2, AudioDrop::UnwantedLanguage)];
            decision.reviews = vec![ReviewReason::NoWantedAudio];
            fs::write(h.job_dir(id).join("state.json"), serde_json::to_string(&record).unwrap()).unwrap();
        }
    }
    h.restart();
    let answers = |words: &[(u32, AudioOverride)]| {
        let audio = words.iter().map(|(stream, action)| AudioTrackOverride {
            title: 0,
            stream: *stream,
            action: action.clone(),
        });
        serde_json::to_value(Overrides { audio: audio.collect(), ..Overrides::default() }).unwrap()
    };
    let approve = |id: &str, more: serde_json::Value| {
        let mut payload = json!({"job": id, "action": "approve"});
        payload.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        request(&h, "review_action", payload)
    };
    let keep = || AudioOverride::Keep { order: Some(0), default: true };
    let both = answers(&[(1, AudioOverride::Drop), (2, AudioOverride::Drop)]);
    // The movie has one title, so to call it not wanted is no way out (KP3-E19).
    let refused = "title t00-00801 would have no sound. Keep at least one of its sound tracks.";
    for (id, more) in [
        ("a-1", json!({"overrides": both})),
        ("a-1", json!({"overrides": answers(&[(1, AudioOverride::Drop), (2, AudioOverride::Commentary)])})),
        ("a-2", json!({})),
        ("a-2", json!({"named": {"t00-00801 audio 1": "drop"}})),
        ("a-2", json!({"overrides": answers(&[(2, AudioOverride::Commentary)])})),
    ] {
        let lines = h.transitions(id).len();
        let answer = approve(id, more.clone());
        assert_eq!(answer["payload"]["message"], json!(refused), "{id} {more}: {answer}");
        assert_eq!(h.transitions(id).len(), lines, "{id} {more}");
        assert!(!h.job_dir(id).join("review.json").exists(), "{id} {more}");
    }
    for (id, more) in [
        ("a-1", json!({"overrides": answers(&[(2, AudioOverride::Drop)])})),
        ("a-2", json!({"overrides": answers(&[(1, keep())])})),
        ("b-1", json!({"overrides": both})),
        ("b-2", json!({})),
    ] {
        let answer = approve(id, more);
        assert_eq!(answer["type"], json!("ok"), "{id} {answer}");
    }
}

/// An approval without an answer that is to be recorded is refused, as one with an answer is, while the job's
/// review-labels.json does not read: nothing is written and the job stays held.
#[test]
fn a_question_is_not_approved_as_it_stands_beside_a_labels_file_that_does_not_read() {
    let h = Harness::new_scripted(vec![], json!({}));
    let own: serde_json::Value = serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    write_held_for_a_commentary(&h, "a-1", &own);
    h.restart();
    let labels = h.job_dir("a-1").join("review-labels.json");
    fs::write(&labels, b"{").unwrap();
    let before = h.transitions("a-1").len();
    let answer = request(&h, "review_action", json!({"job": "a-1", "action": "approve"}));
    let refused = format!("{}: EOF while parsing an object at line 1 column 1", labels.display());
    assert_eq!((&answer["type"], &answer["payload"]["message"]), (&json!("error"), &json!(refused)), "{answer}");
    assert_eq!(h.record("a-1").state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(h.transitions("a-1").len(), before);
    assert!(!h.job_dir("a-1").join("review.json").exists());
    assert_eq!(fs::read(&labels).unwrap(), b"{", "the file is left as it was");
}

/// T35-E9: a mark is taken only from the job's running step; a late mark of an ended or cancelled step, whose
/// generation is not the running one, is dropped, and a job is marked once until its mark is cleared.
#[test]
fn a_struggling_mark_of_another_generation_is_dropped() {
    let mut marks = Struggling::default();
    assert!(!marks.mark("job-1", 0, Some(1)), "a mark of the cancelled step");
    assert!(!marks.mark("job-1", 1, None), "a mark with no step running");
    assert!(!marks.has("job-1"));
    assert!(marks.mark("job-1", 1, Some(1)));
    assert!(!marks.mark("job-1", 1, Some(1)), "already marked");
    assert!(marks.has("job-1") && !marks.has("job-2"));
    assert_eq!(marks.jobs().iter().collect::<Vec<_>>(), ["job-1"]);
    assert!(marks.clear("job-1"));
    assert!(!marks.clear("job-1"));
    assert!(!marks.has("job-1"));
}

/// T35-E34: a job whose count of returns is 2 and that ends has no entry any more: its timer of that round runs no
/// check, and entering the same wait again arms its next timer with a count of 0. A job back in the same wait without
/// ending keeps its count (T35-E30).
#[test]
fn an_ended_jobs_count_of_returns_starts_again_at_its_next_wait() {
    let wait = State::AwaitingShare { return_to: Box::new(State::Ripping) };
    let mut checks = WaitChecks::default();
    checks.entered("job-1", &wait);
    assert_eq!(checks.arm("job-1").1, 0);
    for expected in 1..=2 {
        // A timed check returns the job, a step of it succeeds, and it waits in the same state again.
        checks.returning("job-1");
        checks.left("job-1", true);
        checks.stepped("job-1");
        checks.entered("job-1", &wait);
        assert_eq!(checks.arm("job-1").1, expected, "back in the same wait keeps its count");
    }
    let round = checks.next;
    assert!(checks.armed("job-1"));
    checks.ended("job-1");
    assert!(!checks.armed("job-1"));
    assert!(!checks.take("job-1", round), "a timer of the ended job runs no check");
    checks.entered("job-1", &wait);
    assert_eq!(checks.arm("job-1").1, 0, "the next wait starts at one period");
}

/// T35-E34 with T35-R19: a job returned twice by its timed check fails and takes `retry`, then waits in the same
/// AwaitingShare again. Its first timed check is due after one period, not after the doubled one.
#[test]
fn a_job_that_failed_and_waits_again_is_first_checked_after_one_period() {
    let share = Failure { class: FailureClass::Output, output: Some(lazymkv_core::job::OutputCause::ShareUnreachable) };
    let lost = || ok(Event::TitleRipFailed { failure: share });
    let script = vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", ok(Event::PlanDone { mode: Mode::Direct })),
        ("CheckSpace", ok(Event::SpaceOk)),
        ("RipTitle", lost()),
        ("RipTitle", lost()),
        ("RipTitle", ok(Event::TitleRipFailed { failure: failure(FailureClass::Unknown) })),
        ("CheckSpace", ok(Event::SpaceOk)),
        ("RipTitle", lost()),
        ("RipTitle", StepScript::Hang),
    ];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    let waiting = State::AwaitingShare { return_to: Box::new(State::Ripping) };
    let rips = |h: &Harness| h.steps().calls().iter().filter(|call| *call == "RipTitle").count();
    let first_wait = |h: &Harness, rips_so_far: usize| {
        h.wait("the job waits in AwaitingShare", |h| {
            h.state_of(&a) == "AwaitingShare" && rips(h) == rips_so_far && h.timers().pending().len() == 1
        });
        h.settle();
        assert_eq!(h.record(&a).state, waiting);
    };
    first_wait(&h, 1);
    let period = h.timers().pending()[0];
    h.timers().fire_lasting(period);
    first_wait(&h, 2);
    assert_eq!(h.timers().pending(), vec![2 * period], "the second wait is checked after twice the period");
    h.timers().fire_lasting(2 * period);
    h.wait("the job failed", |h| h.state_of(&a) == "Failed");
    h.settle();
    assert_eq!(request(&h, "retry", json!({"job": a}))["type"], json!("ok"));
    first_wait(&h, 4);
    assert_eq!(h.timers().pending(), vec![period], "a job that ended starts again at one period");
}

/// T35-E32: a volume's hold keeps its two facts apart. The `unfinished` job stands while its job does and ends when
/// that job is gone or no longer Filed and marked; a report for another job never clears it; the floor ends only
/// at an ask that reads more room; either fact holds the volume.
#[test]
fn a_rooms_hold_keeps_its_two_facts_apart() {
    let stands = |job: &str| job == "b-1";
    let mut hold = RoomHold { unfinished: Some("a-1".to_string()), floor: None };
    // The job of `unfinished` is gone or no longer Filed and marked: the fact ends and the volume is free.
    assert!(!hold.held(0, &stands));
    assert_eq!(hold, RoomHold::default());
    hold.unfinished = Some("b-1".to_string());
    assert!(hold.held(0, &stands));
    // A report of another job's deletion, with or without gain, leaves `unfinished` alone; the floor is set.
    hold.done("a-1", RoomEnd::Deleted);
    hold.done("a-1", RoomEnd::NoGain { free: 4 });
    assert_eq!(hold, RoomHold { unfinished: Some("b-1".to_string()), floor: Some(4) });
    // More room than the floor ends the floor only.
    assert!(hold.held(9, &stands));
    assert_eq!(hold, RoomHold { unfinished: Some("b-1".to_string()), floor: None });
    // A pass naming another job leaves it; one naming the job ends it. The floor stays through a pass.
    hold.done("c-1", RoomEnd::NoGain { free: 7 });
    hold.rips_gone(&["a-1".to_string()]);
    assert_eq!(hold.unfinished.as_deref(), Some("b-1"));
    hold.rips_gone(&["b-1".to_string()]);
    assert_eq!(hold, RoomHold { unfinished: None, floor: Some(7) });
    assert!(hold.held(7, &stands));
    assert!(!hold.held(8, &stands));
    // The deletion's own report clears `unfinished` and sets the floor.
    hold.unfinished = Some("b-1".to_string());
    hold.done("b-1", RoomEnd::NoGain { free: 3 });
    assert_eq!(hold, RoomHold { unfinished: None, floor: Some(3) });
    // The larger floor is kept: a late smaller reading lowers nothing, a larger one raises it.
    hold.done("c-1", RoomEnd::NoGain { free: 6 });
    assert_eq!(hold.floor, Some(6));
    hold.done("d-1", RoomEnd::NoGain { free: 4 });
    assert_eq!(hold.floor, Some(6));
    hold.done("d-1", RoomEnd::NoGain { free: 9 });
    assert_eq!(hold.floor, Some(9));
}

/// LF-R13: which jobs a filing decides again, all in one. `busy` keeps the slot until every answer waits for it: that
/// of the job that is filed, then `granted`'s and `queued`'s own. `picked` and `new` were answered before and asked
/// again since.
#[test]
fn a_filing_frees_the_jobs_that_wait_for_the_folder_alone() {
    let found = vec![ReviewReason::FolderFound];
    let decided = |disposition, reasons: &Vec<ReviewReason>| {
        ok(Event::DecisionDone { disposition, reasons: reasons.clone(), has_path: true })
    };
    let held_again = || decided(Disposition::NeedsReview, &found);
    let h = Harness::new_scripted(
        vec![
            ("Decide", StepScript::Hang),
            ("Decide", decided(Disposition::AutoFile, &vec![])),
            ("CheckSpace", ok(Event::SpaceOk)),
            ("Remux", ok(Event::RemuxDone)),
            ("VerifyFile", ok(Event::FileVerified)),
            ("File", ok(Event::FileDone)),
            ("Decide", held_again()),
            ("Decide", held_again()),
            ("Decide", held_again()),
        ],
        json!({}),
    );
    let own: serde_json::Value =
        serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    // The folder is asked about for `film`, with `also` as a second reason and `sure` as the confidence in the title.
    let write = |id: &str, film: i64, also: Option<ReviewReason>, sure: f64, own: &serde_json::Value| {
        write_held_for_a_commentary(&h, id, own);
        let mut record = h.record(id);
        let plan = record.plan.as_mut().unwrap();
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Movie, id: film });
        plan.reviews.clear();
        let decision = record.titles[0].decision.as_mut().unwrap();
        decision.reviews = found.iter().copied().chain(also).collect();
        decision.confidences = lazymkv_core::decision::Confidences { identity: 1.0, title: sure, track: 1.0 };
        fs::write(h.job_dir(id).join("state.json"), serde_json::to_string(&record).unwrap()).unwrap();
    };
    for id in ["busy-1", "filed-1", "granted-1", "queued-1", "waits-1", "unread-1", "picked-1", "new-1"] {
        write(id, 900001, None, 1.0, &own);
    }
    for (id, folder) in [("picked-1", json!({"use": "Renamed Since"})), ("new-1", json!("new"))] {
        let review = json!({"format": "lazymkv review v1", "overrides": {"folder": folder}, "reviews": []});
        fs::write(h.job_dir(id).join("review.json"), review.to_string()).unwrap();
    }
    write("doubt-1", 900001, Some(ReviewReason::CommentaryDetected), 1.0, &own);
    write("unsure-1", 900001, None, 0.5, &own);
    write("another-1", 900002, None, 1.0, &own);
    let mut elsewhere = own.clone();
    elsewhere["movies_root"] = json!(h.library().parent().unwrap().join("Old Movies"));
    write("elsewhere-1", 900001, None, 1.0, &elsewhere);
    fs::write(h.job_dir("unread-1").join("review.json"), "{").unwrap();
    let entry = json!({"kind": "movie", "tmdb_id": 900001, "title": "Synthetic Movie", "root": own["movies_root"],
                       "folder": null, "how": "answer", "job": "earlier-1", "time_unix": 1});
    let entries = json!({"format": "lazymkv folders v1", "folders": [entry]});
    fs::write(h.data().join("folders.json"), entries.to_string()).unwrap();
    h.restart();

    for id in ["busy-1", "filed-1", "granted-1", "queued-1"] {
        let answer = json!({"job": id, "action": "approve", "overrides": {"folder": "new"}});
        let taken = request(&h, "review_action", answer);
        assert_eq!(taken["type"], "ok", "{id}: {taken}");
    }
    assert_eq!(request(&h, "cancel", json!({"job": "busy-1"}))["type"], "ok");
    let decisions = |id: &str| {
        h.transitions(id).iter().filter(|line| matches!(line.event, Some(Event::DecisionDone { .. }))).count()
    };
    h.wait("the last of the three decided again", |_| decisions("waits-1") == 1);
    h.settle();

    let known_now = |id: &str| {
        let log = fs::read_to_string(h.job_dir(id).join("job.log")).unwrap_or_default();
        log.matches("library folder: the folder of this film or show is known now, so the job is decided again").count()
    };
    let approvals = |id: &str| -> Vec<(Option<FolderAnswer>, Vec<ReviewReason>)> {
        let events = h.transitions(id).into_iter().filter_map(|line| line.event);
        let approval = |event| match event {
            Event::ReviewApproved { overrides, approved_reasons } => Some((overrides.folder, approved_reasons)),
            _ => None,
        };
        events.filter_map(approval).collect()
    };
    assert_eq!(h.record("filed-1").state, State::Filed);
    for id in ["granted-1", "queued-1"] {
        assert_eq!((approvals(id), known_now(id)), (vec![(Some(FolderAnswer::New), found.clone())], 0), "{id}");
    }
    assert_eq!((approvals("waits-1"), known_now("waits-1")), (vec![(None, vec![])], 1));
    for id in ["doubt-1", "unsure-1", "another-1", "elsewhere-1", "unread-1", "picked-1", "new-1"] {
        assert_eq!((approvals(id), known_now(id), decisions(id)), (vec![], 0, 0), "{id}");
    }
    let said = h.engine_log();
    let unread = format!("unread-1: {}: ", h.job_dir("unread-1").join("review.json").display());
    assert_eq!(said.matches(&unread).count(), 1, "{said}");
}

/// LF-R13: a folders.json that does not read frees no job, and the engine's log says so once for the filing.
#[test]
fn a_folders_json_that_does_not_read_frees_no_job() {
    let filing = vec![("File", ok(Event::FileDone))];
    let h = Harness::new_scripted(filing, json!({}));
    let own: serde_json::Value =
        serde_json::from_slice(&fs::read(h.data().join("settings.json")).unwrap()).unwrap();
    for (id, state) in [("filed-1", State::Verified), ("waits-1", State::NeedsReview { held: Held::DispositionGate })] {
        write_held_for_a_commentary(&h, id, &own);
        let mut record = h.record(id);
        let plan = record.plan.as_mut().unwrap();
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900001 });
        plan.reviews.clear();
        let decision = record.titles[0].decision.as_mut().unwrap();
        decision.reviews = vec![ReviewReason::FolderFound];
        decision.confidences = lazymkv_core::decision::Confidences { identity: 1.0, title: 1.0, track: 1.0 };
        record.state = state;
        fs::write(h.job_dir(id).join("state.json"), serde_json::to_string(&record).unwrap()).unwrap();
    }
    let path = h.data().join("folders.json");
    fs::write(&path, "{").unwrap();
    h.restart();
    h.wait("the job filed", |h| h.record("filed-1").state == State::Filed);
    h.settle();
    assert_eq!(h.transitions("waits-1").len(), 0);
    assert_eq!(h.engine_log().matches(&format!("folders: {}: ", path.display())).count(), 1, "{}", h.engine_log());
}

/// A job as the owner holds it, with a record in `state` and `rip_deleted_unix` as given.
fn held_job(id: &str, state: State, rip_deleted_unix: Option<u64>) -> Job {
    let record = lazymkv_core::record::JobRecord {
        format: lazymkv_core::record::JOB_FORMAT.to_string(),
        id: id.to_string(),
        fingerprint: "0".repeat(32),
        disc_id: None,
        drive: "tok0".to_string(),
        created_unix: 1,
        updated_unix: 1,
        state,
        message: None,
        rip_again: false,
        profile: lazymkv_core::profile::JOB_PROFILE_FILE.to_string(),
        plan: None,
        titles: vec![],
        filed_unix: Some(1),
        collisions: vec![],
        notes: vec![],
        tuning_copy: None,
        rip_deleted_unix,
        copy_read_failures: 0,
        titles_read: 0,
        unread: false,
    };
    Job {
        record,
        settings: lazymkv_core::settings::Settings::default(),
        generation: 0,
        disc: None,
        lookups: Arc::new(Mutex::new(Default::default())),
        edits: vec![],
    }
}

/// T35-E32: the owner's real predicate for the `unfinished` fact, through `room_held_in`: the hold stands only while
/// its job is among the owner's jobs, `Filed`, with `rip_deleted_unix` set. Gone, no longer `Filed` and unmarked each
/// end the hold, so the ask is not refused for it; a job that is `Filed` and marked refuses the ask.
#[test]
fn the_owners_unfinished_hold_stands_only_for_a_filed_marked_job() {
    let held = |jobs: &BTreeMap<String, Job>| {
        let mut holds = BTreeMap::new();
        holds.insert("/v".to_string(), RoomHold { unfinished: Some("a-1".to_string()), floor: None });
        let refused = room_held_in(&mut holds, jobs, "/v", 0);
        assert_eq!(holds.contains_key("/v"), refused, "a volume with no fact is removed");
        refused
    };
    let mut jobs = BTreeMap::new();
    assert!(!held(&jobs), "the job is gone from the engine's jobs");
    jobs.insert("a-1".to_string(), held_job("a-1", State::Discarded, Some(5)));
    assert!(!held(&jobs), "the job is no longer Filed");
    jobs.insert("a-1".to_string(), held_job("a-1", State::Filed, None));
    assert!(!held(&jobs), "the job is Filed but not marked");
    jobs.insert("a-1".to_string(), held_job("a-1", State::Filed, Some(5)));
    assert!(held(&jobs), "the job is Filed and marked");
    // Another volume says nothing.
    let mut holds = BTreeMap::new();
    assert!(!room_held_in(&mut holds, &jobs, "/w", 0));
}

/// Sentence 10 (Z20): the fallback's note says why for every way a copy job falls back to direct mode, a copy's scan
/// that fails as well as a second read failure, and sends the owner to job.log for the reason.
#[test]
fn the_fallback_note_says_why_is_in_the_log() {
    assert_eq!(
        note_detail(Note::DirectModeFallback),
        "the whole-disc copy could not be used, so the job switched to direct mode for its most likely titles \
         (spec 6.3); job.log says why"
    );
}

/// A copy job's disc phase, from RunScan to Ejected after the copy (T36-R24).
fn copy_phase() -> Vec<(&'static str, StepScript)> {
    vec![
        ("RunScan", ok(Event::ScanDone)),
        ("Plan", ok(Event::PlanDone { mode: Mode::Copy })),
        ("CheckSpace", ok(Event::SpaceOk)),
        ("CopyDisc", ok(Event::CopyDone { scan_listed_titles: true, hash_errors: false })),
        ("Eject", ok(Event::Ejected)),
    ]
}

/// PU5-R11, design part 5.2: the eject after a copy's first read failure panics. The job does not stay in Copying with
/// no step: it fails as MediaReadError, as after any failed eject there, gives the token back, and its disc put in
/// again copies again.
#[test]
fn a_panicking_eject_after_an_unread_copy_leaves_the_job_to_its_disc() {
    let class = FailureClass::MediaReadError;
    let mut script = copy_phase();
    script[3] = ("CopyDisc", ok(Event::CopyFailed { failure: failure(class), second: false }));
    script[4] = ("Eject", StepScript::Panic("scripted eject panic"));
    script.push(("RunScan", StepScript::Hang));
    script.push(("CopyDisc", StepScript::Hang));
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("Failed", |h| reached(h, &a, "Failed"));
    h.settle();
    let record = h.record(&a);
    assert_eq!(record.state, State::Failed { class, from: Box::new(State::Copying) });
    assert_eq!(record.message.as_deref(), Some("the step panicked: scripted eject panic"));
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|sent| sent.event).collect();
    assert_eq!(sent, [NotifyEvent::Failed { class }, NotifyEvent::EjectFailed]);
    h.insert("tok1", "disc-b");
    h.wait("disc-b scanning", |h| h.steps().calls().last().map(String::as_str) == Some("RunScan"));
    h.remove("tok1");
    h.remove("tok0");
    h.insert("tok0", "disc-a");
    h.wait("the copy again", |h| h.steps().calls().last().map(String::as_str) == Some("CopyDisc"));
    assert_eq!(h.record(&a).state, State::Copying);
}

/// PU5-R12, for a job that cannot read a title and for one whose copy cannot be read: a successful eject takes the disc
/// from the job at once. The scripted eject reports no removal, so the `retry` is sent before the drive says the disc
/// is gone, and it is refused. The report that comes later is not fed to the job, and the disc put in again is new to
/// it.
#[test]
fn a_retry_between_the_eject_and_the_drives_removal_is_refused() {
    let class = FailureClass::MediaReadError;
    let mut ripping = disc_phase();
    ripping[3] = ("RipTitle", ok(Event::TitleUnreadable));
    ripping[4] = ("RipTitle", ok(Event::DiscUnfinished));
    ripping.push(("RipTitle", StepScript::Hang));
    let mut copying = copy_phase();
    copying[3] = ("CopyDisc", ok(Event::CopyFailed { failure: failure(class), second: false }));
    copying.push(("CopyDisc", StepScript::Hang));
    for (script, from, again) in [(ripping, State::Ripping, "RipTitle"), (copying, State::Copying, "CopyDisc")] {
        let h = Harness::new_scripted(script, json!({}));
        h.insert("tok0", "disc-a");
        let a = id_of(&h, "disc-a");
        h.wait("Failed", |h| reached(h, &a, "Failed"));
        h.settle();
        let fingerprint = h.fingerprint("disc-a");
        assert_eq!(h.drives_json()["drives"]["tok0"]["fingerprint"], json!(fingerprint), "no removal is reported yet");
        let failed = State::Failed { class, from: Box::new(from.clone()) };
        let lines = h.transitions(&a).len();
        let reply = request(&h, "retry", json!({"job": a}));
        assert_eq!(reply["type"], json!("error"), "{from:?}: {reply}");
        assert!(reply.to_string().contains(&waits_for_its_disc(&a)), "{reply}");
        h.remove("tok0");
        h.wait("tok0 emptied", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
        h.settle();
        assert_eq!((h.record(&a).state, h.transitions(&a).len()), (failed, lines));
        h.insert("tok0", "disc-a");
        h.wait("the step again", |h| h.steps().calls().last().map(String::as_str) == Some(again));
        assert_eq!(line_of(&h, &a, &Event::MediaArrived).new, from);
        assert_eq!(h.job_ids(), [a]);
    }
}

/// PU5-R12 and PU5-R14: a job whose scan failed on a read error waits for its disc like one that cannot read a title.
/// With the disc out, `retry` is refused, and the disc put in again scans under the same job.
#[test]
fn a_retry_of_an_unscanned_disc_that_is_out_is_refused() {
    let class = FailureClass::MediaReadError;
    let script = vec![("RunScan", ok(Event::ScanFailed { failure: failure(class) })), ("RunScan", StepScript::Hang)];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("Failed", |h| reached(h, &a, "Failed"));
    h.settle();
    let failed = State::Failed { class, from: Box::new(State::Fingerprinted) };
    assert_eq!(h.record(&a).state, failed);
    h.remove("tok0");
    h.wait("tok0 emptied", |h| h.drives_json()["drives"]["tok0"]["fingerprint"].is_null());
    h.settle();
    let lines = h.transitions(&a).len();
    let reply = request(&h, "retry", json!({"job": a}));
    assert_eq!(reply["type"], json!("error"), "{reply}");
    assert!(reply.to_string().contains(&waits_for_its_disc(&a)), "{reply}");
    assert_eq!((h.record(&a).state, h.transitions(&a).len()), (failed, lines));
    h.insert("tok0", "disc-a");
    h.wait("the scan again", |h| h.steps().calls() == ["RunScan", "RunScan"]);
    assert_eq!(line_of(&h, &a, &Event::MediaArrived).new, State::Fingerprinted);
    assert_eq!(h.job_ids(), [a]);
}

/// PU5-R12: a slot-loading drive may report no removal after an eject, only the arrival of the disc put in again. The
/// job, which took the disc as out at its eject, goes on with it.
#[test]
fn an_arrival_without_a_removal_after_the_eject_resumes_the_job() {
    let mut script = disc_phase();
    script[3] = ("RipTitle", ok(Event::TitleUnreadable));
    script[4] = ("RipTitle", ok(Event::DiscUnfinished));
    script.push(("RipTitle", StepScript::Hang));
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("Failed", |h| reached(h, &a, "Failed"));
    h.settle();
    h.insert("tok0", "disc-a");
    h.wait("the rip again", |h| h.transitions(&a).last().unwrap().event == Some(Event::MediaArrived));
    h.settle();
    assert_eq!(h.record(&a).state, State::Ripping);
    assert_eq!(h.steps().calls().last().map(String::as_str), Some("RipTitle"));
    assert_eq!(h.job_ids(), [a]);
}

/// The hold after the copy: the job's transition HoldForReview from Ejected after the copy.
fn the_hold(h: &Harness, id: &str) -> Transition {
    let lines = h.transitions(id);
    let found = lines.iter().find(|line| matches!(line.event, Some(Event::HoldForReview { .. })));
    found.cloned().unwrap_or_else(|| panic!("no HoldForReview line: {lines:?}"))
}

/// T36-R24: the owner feeds HoldForReview once a copy job's transition into `Ejected { after_copy: true }` is
/// persisted. Its reasons are the job summary's; this record has none, so it is title_ambiguous (a copy job always goes
/// to review).
#[test]
fn a_job_ejected_after_its_copy_is_fed_the_hold() {
    let h = Harness::new_scripted(copy_phase(), json!({}));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    h.wait("held after the copy", |h| reached(h, &a, "NeedsReview"));
    h.settle();
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
    let hold = the_hold(&h, &a);
    assert_eq!(hold.old, Some(State::Ejected { after_copy: true }));
    assert_eq!(hold.event, Some(Event::HoldForReview { reasons: vec![ReviewReason::TitleAmbiguous] }));
    let told = NotifyEvent::NeedsReview { reasons: vec![ReviewReason::TitleAmbiguous] };
    assert!(h.notifications().iter().any(|sent| sent.event == told), "{:?}", h.notifications());
    assert_eq!(h.steps().calls(), ["RunScan", "Plan", "CheckSpace", "CopyDisc", "Eject"]);
}

/// T36-R24, ruling W23: a hold whose transition could not be persisted is kept, the job stays Ejected after its copy,
/// and the hold is fed again at the refeed timer.
#[test]
fn a_hold_that_could_not_be_persisted_is_fed_again() {
    let h = Harness::new_scripted(copy_phase(), json!({}));
    h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::HoldForReview { .. })));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    let kept = format!("{a}: keeps its persisted state Ejected; HoldForReview is fed again in 1 minute");
    h.wait("the hold kept", |h| h.engine_log().contains(&kept));
    assert_eq!(h.record(&a).state, State::Ejected { after_copy: true });
    h.allow_persists();
    h.fire_timers();
    h.wait("held after the copy", |h| reached(h, &a, "NeedsReview"));
    h.settle();
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
    assert_eq!(the_hold(&h, &a).old, Some(State::Ejected { after_copy: true }));
}

/// T36-R24: a job the engine left in `Ejected { after_copy: true }` (its hold was not persisted before the stop) is fed
/// the hold at the restart, after its EngineRestart.
#[test]
fn a_restart_holds_a_job_left_ejected_after_its_copy() {
    let h = Harness::new_scripted(copy_phase(), json!({}));
    h.refuse_persists(|_, transition| matches!(transition.event, Some(Event::HoldForReview { .. })));
    h.insert("tok0", "disc-a");
    let a = id_of(&h, "disc-a");
    let kept = format!("{a}: keeps its persisted state Ejected; HoldForReview is fed again in 1 minute");
    h.wait("the hold kept", |h| h.engine_log().contains(&kept));
    h.allow_persists();
    h.restart();
    h.wait("held after the copy", |h| reached(h, &a, "NeedsReview"));
    h.settle();
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
    let lines = h.transitions(&a);
    let restarted = lines.iter().position(|line| matches!(line.event, Some(Event::EngineRestart { .. })));
    let held = lines.iter().position(|line| matches!(line.event, Some(Event::HoldForReview { .. })));
    assert!(restarted.is_some() && held > restarted, "{lines:?}");
    assert_eq!(the_hold(&h, &a).event, Some(Event::HoldForReview { reasons: vec![ReviewReason::TitleAmbiguous] }));
}

/// Sentence 13's numbers read as sentence 3's: one number, a run, a run and one more, and runs with a gap.
#[test]
fn a_discs_episode_numbers_read_as_the_summary_reads_them() {
    assert_eq!(episode_numbers_text(&[4]), "episode 4");
    assert_eq!(episode_numbers_text(&[1, 2, 3, 4]), "episodes 1 to 4");
    assert_eq!(episode_numbers_text(&[5, 1, 2, 3, 3]), "episodes 1 to 3 and 5");
    assert_eq!(episode_numbers_text(&[1, 3, 5, 6]), "episodes 1, 3 and 5 to 6");
    assert_eq!(episode_numbers_text(&[2, 7]), "episodes 2 and 7");
}

// ---- What a drive holds (the desktop app's engine part, task 2) ----

/// Settings under which a walk waits for its volume as long as a test needs.
fn patient() -> serde_json::Value {
    json!({"drive_ready_timeout_s": 600})
}

/// Moves the volume `root` away, so a walk of it waits, and gives where it is now.
fn put_away(root: &Path) -> PathBuf {
    let away = root.with_extension("away");
    std::fs::rename(root, &away).unwrap();
    away
}

#[test]
fn a_disc_being_walked_is_reading() {
    let h = Harness::new_scripted(vec![], patient());
    let mut peer = Peer::open(&h);
    let root = h.volume_root("disc-a");
    let away = put_away(&root);
    h.insert_root("tok0", &root);
    h.deliver();
    peer.until_drives(&["tok0 reading"]);
    std::fs::rename(&away, &root).unwrap();
    peer.until_drives(&["tok0 disc DISC-A"]);
}

/// The walk after a `settings_set` is the engine's own business: the disc in the drive is known already.
#[test]
fn the_walk_that_settings_set_starts_leaves_the_drive_at_disc() {
    let h = Harness::new_scripted(vec![], json!({"staging_root": null}));
    let mut peer = Peer::open(&h);
    let root = h.volume_root("disc-a");
    h.insert("tok0", "disc-a");
    h.deliver();
    peer.until_drives(&["tok0 disc DISC-A"]);
    let away = put_away(&root);
    assert_eq!(request(&h, "settings_set", patient())["type"], json!("ok"));
    let during = peer.overview(|overview| overview["settings"]["drive_ready_timeout_s"] == json!(600));
    assert_eq!(drives_in(&during), ["tok0 disc DISC-A"]);
    std::fs::rename(&away, &root).unwrap();
    let refused = "tok0: no job starts: staging_root is unset";
    h.wait("the second walk", |h| h.engine_log().matches(refused).count() == 2);
    assert_eq!(drives_now(&h), ["tok0 disc DISC-A"]);
}

/// The desktop app shows the parts of a waiting or failed job on its page, and those of the notice as Windows' message.
/// Both are made from the same record, so they say the same, and a new client reads them too.
#[test]
fn the_notice_and_the_summary_have_the_same_parts() {
    let scan = |class| {
        let event = Some(Event::ScanFailed { failure: failure(class) });
        ("RunScan", StepScript::Result(StepResult { event, message: Some("made-up sentence".to_string()) }))
    };
    let h = Harness::new_scripted(vec![scan(FailureClass::ToolMissing), scan(FailureClass::Unknown)], json!({}));
    let mut peer = Peer::open(&h);
    for (disc, event, said) in [
        ("disc-a", "waiting", "A program I need is missing or too old. I go on by myself once it is there."),
        ("disc-b", "failed", "Something went wrong, and this disc is not filed."),
    ] {
        let id = id_of(&h, disc);
        h.insert("tok0", disc);
        h.deliver();
        let notice = peer.until(|line| line["type"] == json!("notice") && line["payload"]["job_id"] == json!(id));
        let notice = &notice["payload"];
        assert_eq!(notice["event"], json!(event));
        let update = peer.until(|line| {
            line["type"] == json!("job_update") && line["payload"]["id"] == json!(id)
                && !line["payload"]["sentence"].is_null()
        });
        let update = &update["payload"];
        assert_eq!(update["sentence"], notice["message"]);
        let name = disc.to_uppercase();
        let parts = json!({"about": format!("The disc \"{name}\""), "said": said, "details": "made-up sentence"});
        assert_eq!((&notice["plain"], &update["plain"]), (&parts, &parts), "{disc}");
        let jobs = Peer::open(&h).overview(|overview| !overview["jobs"].is_null())["jobs"].take();
        let shown = jobs.as_array().unwrap().iter().find(|job| job["id"] == json!(id)).unwrap();
        assert_eq!(shown["plain"], parts, "{disc}");
        h.remove("tok0");
    }
    // The disc of the failed job is out now, and only then its sentence asks for it (SP-E87). The host lists no drives
    // here, so one without a disc is not shown at all.
    Peer::open(&h).until_drives(&[]);
    let id = json!(id_of(&h, "disc-b"));
    let jobs = Peer::open(&h).overview(|overview| !overview["jobs"].is_null())["jobs"].take();
    let shown = jobs.as_array().unwrap().iter().find(|job| job["id"] == id).unwrap();
    let said = "Something went wrong, and this disc is not filed. Before you try again, put the disc in the drive.";
    assert_eq!(shown["plain"]["said"], json!(said));
}

/// The failure is reported as every failed walk is, but the drive shows what is in it now.
#[test]
fn a_late_failure_of_a_disc_that_is_gone_changes_nothing() {
    let failed_once = |h: &Harness| {
        h.wait("the failure", |h| !h.notifications().is_empty());
        let sent = h.notifications();
        assert_eq!(sent.len(), 1);
        assert_eq!((sent[0].drive.as_deref(), sent[0].job_id.clone()), (Some("tok0"), None));
        let sentence = "tok0: the volume did not appear within drive_ready_timeout_s (1 s)";
        assert_eq!(h.engine_log().matches(sentence).count(), 1);
    };
    let missing = |h: &Harness, name: &str| h.data().parent().unwrap().join("volumes").join(name);

    // Pulled out during the walk.
    let h = Harness::new_scripted(vec![], json!({}));
    h.host().set_optical_drives(&["tok0"]);
    Peer::open(&h).until_drives(&["tok0 empty"]);
    h.insert_root("tok0", &missing(&h, "first"));
    h.remove("tok0");
    failed_once(&h);
    Peer::open(&h).until_drives(&["tok0 empty"]);

    // Another disc in its place. The engine reads the settings at each arrival, so only the second walk is patient.
    let h = Harness::new_scripted(vec![], json!({}));
    let mut peer = Peer::open(&h);
    h.insert_root("tok0", &missing(&h, "first"));
    h.deliver();
    peer.until_drives(&["tok0 reading"]);
    let file = h.data().join("settings.json");
    let mut settings: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    settings["drive_ready_timeout_s"] = json!(600);
    lazymkv_platform::write_atomic(&file, settings.to_string().as_bytes()).unwrap();
    h.remove("tok0");
    h.insert_root("tok0", &missing(&h, "second"));
    failed_once(&h);
    Peer::open(&h).until_drives(&["tok0 reading"]);
}

#[test]
fn a_late_success_of_a_disc_that_is_gone_changes_nothing() {
    let h = Harness::new_scripted(vec![], patient());
    let root = h.volume_root("disc-a");
    let away = put_away(&root);
    h.insert_root("tok0", &root);
    h.remove("tok0");
    h.insert_root("tok0", &root.with_file_name("second"));
    h.wait("the removal", |h| h.drives_json()["drives"]["tok0"] == json!({"fingerprint": null, "handled": false}));
    std::fs::rename(&away, &root).unwrap();
    let dropped = "tok0: the disc was removed before its arrival was handled";
    h.wait("the late walk's end", |h| h.engine_log().contains(dropped));
    Peer::open(&h).until_drives(&["tok0 reading"]);
}

/// The start walks each disc before a client can connect, also one whose job goes on and that is no arrival.
#[test]
fn a_disc_that_is_in_at_the_start_is_a_disc() {
    let script = vec![("RunScan", StepScript::Hang), ("RunScan", StepScript::Hang)];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    h.wait("the scan", |h| h.steps().calls() == ["RunScan"]);
    h.restart();
    assert_eq!(drives_now(&h), ["tok0 disc DISC-A"]);
}
