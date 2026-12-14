//! Whole jobs in whole-disc copy mode over the stand-ins (phase 3 design part 10, part 14.2 item 5; plan Task 13): a
//! film forced into copy mode is copied, scanned, ejected, held, answered, extracted and filed; a job held a second
//! time at the gate; a copy that fell back to a direct rip; and a second disc while the first is held after its copy.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{approve_titles, copy_only, held_after_copy, Client};
use lazymkv_core::job::{Event, Held, NotifyEvent, State};
use lazymkv_core::plan::Mode;
use lazymkv_core::record::TuningCopy;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{DocTitle, HeldAs, ItemKind, ReviewDoc};
use lazymkv_engine::testkit::Harness;
use lazymkv_platform::{Reach, Spawn};
use serde_json::json;

/// The film's title, and the second title the copy plan offers.
const KEY: &str = "t00-00800";
const CUT_KEY: &str = "t01-00801";

/// The second disc of these tests: a synthetic volume, answered by the stand-ins as movie-direct is.
const SECOND: &str = "disc-b";

/// movie-direct planned in copy mode and copied (T36-E16's stack: the copy plan, the copy, then `variant` when given),
/// with the scenarios `below` laid between movie-direct and the copy plan, and with `settings`.
fn harness_with(below: &[&str], variant: Option<&str>, settings: serde_json::Value) -> Harness {
    let mut scenarios = vec!["movie-direct"];
    scenarios.extend_from_slice(below);
    scenarios.extend(["movie-direct-copy-plan", "movie-direct-copy"]);
    scenarios.extend(variant);
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings)
}

/// `harness_with` with `copy_only`'s settings: no film is ripped directly, so the plan is in copy mode (T34-R4).
fn copy_harness(variant: Option<&str>) -> Harness {
    harness_with(&[], variant, copy_only())
}

/// A client that has read its snapshot.
fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

/// The engine's review document of `id`, read as the owner's tools read it.
fn document(c: &mut Client, id: &str) -> ReviewDoc {
    serde_json::from_value(c.ok("review", json!({"job": id}))).expect("the engine's document is a review document")
}

/// The job ID of the disc `disc`.
fn job_id(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Waits until `id` is Filed or Failed; the test fails, with the job's message, unless it is Filed.
fn wait_filed(h: &Harness, id: &str) {
    h.wait("Filed or Failed", |h| ["Filed", "Failed"].contains(&h.state_of(id).as_str()));
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
}

/// Waits until `id` is held at the disposition gate, Filed or Failed, lets the engine settle, and asserts the gate.
fn wait_gate(h: &Harness, id: &str) {
    let gate = State::NeedsReview { held: Held::DispositionGate };
    let ended = |h: &Harness| ["Filed", "Failed"].contains(&h.state_of(id).as_str()) || h.record(id).state == gate;
    h.wait("held at the gate", |h| h.job_ids().iter().any(|job| job == id) && ended(h));
    h.settle();
    assert_eq!(h.record(id).state, gate, "{:?}", h.record(id).message);
}

/// The extractions the engine asked of makemkvcon: each spawn whose arguments hold `mkv` and a `file:` source.
fn extractions(h: &Harness) -> Vec<Spawn> {
    let extracts = |spawn: &Spawn| {
        spawn.args.iter().any(|arg| arg == "mkv") && spawn.args.iter().any(|arg| arg.starts_with("file:"))
    };
    h.spawns().into_iter().filter(extracts).collect()
}

/// `<staging>/<id>/extract/<key>`, a title's extraction folder (T36-R18).
fn extract_dir(h: &Harness, id: &str, key: &str) -> PathBuf {
    h.staging().join(id).join("extract").join(key)
}

/// The events of the job's persisted transitions, in order.
fn events(h: &Harness, id: &str) -> Vec<Event> {
    h.transitions(id).into_iter().filter_map(|line| line.event).collect()
}

/// The `new` state of each of the job's transitions, with a state that repeats the one before it left out.
fn states(h: &Harness, id: &str) -> Vec<State> {
    let mut seen: Vec<State> = Vec::new();
    for line in h.transitions(id) {
        if seen.last() != Some(&line.new) {
            seen.push(line.new);
        }
    }
    seen
}

/// Design part 14.2 item 5, the pull request's ending on stand-ins: a film forced into copy mode (`copy_only`) is
/// copied whole, its copy is scanned while the disc is in, the disc is ejected and `disc_done` sent, and the job is
/// held after its copy with a sheet that offers both titles from the scans. The owner's answer names the film; the
/// film alone is extracted from the copy, verified, put through the file phase and filed, and `filed` is sent. The
/// states the job passed through are asserted in order.
#[test]
fn a_film_forced_into_copy_mode_is_copied_held_extracted_and_filed() {
    let h = copy_harness(None);
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    h.settle();
    let record = h.record(&id);
    assert_eq!(record.plan.as_ref().unwrap().mode, Mode::Copy);
    assert!(h.staging().join(&id).join("backup").join("BDMV").join("index.bdmv").is_file(), "the copy");
    for file in ["backup.txt", "copy-scan.txt"] {
        assert!(h.job_dir(&id).join(file).is_file(), "{file}");
    }
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|sent| sent.event).collect();
    assert!(sent.contains(&NotifyEvent::DiscDone), "{sent:?}");
    assert!(sent.iter().any(|event| matches!(event, NotifyEvent::NeedsReview { .. })), "{sent:?}");
    assert!(extractions(&h).is_empty(), "nothing is extracted before the answer");

    // The sheet of the hold after the copy: both offered titles, from the scans alone.
    let doc = document(&mut c, &id);
    assert_eq!(doc.held, HeldAs::AfterCopy);
    let keys: Vec<&str> = doc.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!(keys, [KEY, CUT_KEY]);
    let only_titles = |title: &DocTitle| title.items.iter().all(|item| item.kind == ItemKind::Title);
    assert!(doc.titles.iter().all(|title| !title.items.is_empty() && only_titles(title)), "{:?}", doc.titles);

    approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    h.settle();
    let expected = [
        State::Detected,
        State::Fingerprinted,
        State::Scanned,
        State::Planned { mode: Mode::Copy },
        State::Copying,
        State::RipVerified { after_copy: true },
        State::Ejected { after_copy: true },
        State::NeedsReview { held: Held::AfterCopy },
        State::Extracting,
        State::Inspecting,
        State::Decided { approved: None },
        State::Remuxing,
        State::Verified,
        State::Filed,
    ];
    assert_eq!(states(&h, &id), expected);
    let ran = extractions(&h);
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert!(ran[0].args.last().unwrap().ends_with(KEY), "{ran:?}");
    assert!(extract_dir(&h, &id, KEY).join("title_t00.mkv").is_file());
    assert!(!h.staging().join(&id).join("rip").exists(), "a rip folder was made");
    let record = h.record(&id);
    let film = common::title(&record, KEY);
    assert!(film.verified && film.filed.is_some(), "{film:?}");
    assert!(common::title(&record, CUT_KEY).filed.is_none());
    assert!(h.library().join(common::FINAL).is_file());
    h.wait("filed sent", |h| h.notifications().iter().any(|sent| sent.event == NotifyEvent::Filed));
}

/// OR-11 of 2026-12-14 (AC-9 of phase 3's acceptance): the title the owner's answer leaves out is never extracted,
/// so Decide's job.log line for it says so, and not that its rip is kept.
#[test]
fn a_title_never_extracted_gets_its_own_not_wanted_line() {
    let h = copy_harness(None);
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(common::title(&h.record(&id), CUT_KEY).attempts, 0, "the left-out title was extracted");
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let line = format!("{CUT_KEY}: not wanted; nothing is filed for it and it was never extracted from the copy");
    assert_eq!(log.matches(&line).count(), 1, "{log}");
    assert!(!log.contains("its rip is kept"), "{log}");
}

/// Phase 3 pull request 7, Task 1b: a copy-mode job that keeps tuning evidence and whose answer leaves the second title
/// not wanted is filed and its tuning copy lands. The dataset holds the film's folder and none for the title that was
/// never extracted, whose missing staged folder once kept the copy pending for good.
#[test]
fn a_copy_mode_job_with_a_title_not_wanted_lands_its_tuning_copy() {
    let mut settings = copy_only();
    settings["keep_tuning_evidence"] = json!(true);
    let h = harness_with(&[], None, settings);
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    approve_titles(&mut c, &id, 0);
    wait_filed(&h, &id);
    h.wait("the copy's state", |h| h.record(&id).tuning_copy != Some(TuningCopy::Pending));
    assert_eq!(h.record(&id).tuning_copy, Some(TuningCopy::Done));
    let dataset = h.tuning().join("dataset").join(&id);
    assert!(dataset.join(KEY).is_dir(), "{}", dataset.display());
    assert!(!dataset.join(CUT_KEY).exists(), "{}", dataset.display());
}

/// Phase 3 pull request 7, Task 1b: both titles are wanted at the hold after the copy and both are extracted; the hash
/// errors hold the job again at the gate, where the cut is answered not wanted, and the job is filed. The tuning root
/// does not answer until the job is filed, so the copy is first made by the engine's start after that, once the cut is
/// not wanted. The cut was extracted, so its staged tuning data is kept: the dataset holds both titles' staged files
/// (T36-E21). It was extracted, so its job.log line is still sentence 22, that its rip is kept (OR-11).
#[test]
fn a_title_extracted_and_then_not_wanted_keeps_its_tuning_data() {
    let mut settings = copy_only();
    settings["keep_tuning_evidence"] = json!(true);
    let h = harness_with(&[], Some("movie-direct-copy-hash"), settings);
    let id = held_after_copy(&h, "movie-direct");
    let tuning = h.tuning().to_str().unwrap().to_string();
    h.shares().set_reach(&tuning, Reach::Unreachable("gone".to_string()));
    let mut c = client(&h);
    let cut = json!({"title": 1, "role": "cut", "edition": "Extended Cut"});
    let both = json!({"titles": [{"title": 0, "role": "feature"}, cut]});
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": both}));
    wait_gate(&h, &id);
    assert_eq!(extractions(&h).len(), 2, "{:?}", extractions(&h));
    let film_only = json!({"titles": [{"title": 0, "role": "feature"}, {"title": 1, "role": "ignored"}]});
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": film_only}));
    wait_filed(&h, &id);
    drop(c);
    h.settle();
    assert!(common::title(&h.record(&id), CUT_KEY).filed.is_none());
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    let line = format!("{CUT_KEY}: not wanted; nothing is filed for it and its rip is kept");
    assert_eq!(log.matches(&line).count(), 1, "{log}");
    assert_eq!(h.record(&id).tuning_copy, Some(TuningCopy::Pending));
    h.shares().set_reach(&tuning, Reach::Reachable);
    // The engine's start retries every pending copy.
    h.restart();
    h.wait("the copy's state", |h| h.record(&id).tuning_copy != Some(TuningCopy::Pending));
    assert_eq!(h.record(&id).tuning_copy, Some(TuningCopy::Done));
    let dataset = h.tuning().join("dataset").join(&id);
    for key in [KEY, CUT_KEY] {
        assert!(dataset.join(key).join("audio-proxy.json").is_file(), "{key} in {}", dataset.display());
    }
}

/// The copy scenarios with two English subtitle streams on the film: movie-direct-two-subs under the copy plan, for its
/// answers to the subtitle evidence, and movie-direct-copy-two-subs over the copy, whose disc scan, copy scan and
/// mkvmerge answers carry the two streams.
fn two_subs_harness() -> Harness {
    harness_with(&["movie-direct-two-subs"], Some("movie-direct-copy-two-subs"), copy_only())
}

/// The subtitle streams the items of title `key` of `doc` answer, in order.
fn subtitle_streams(doc: &ReviewDoc, key: &str) -> Vec<u32> {
    let title = doc.titles.iter().find(|title| title.key == key).unwrap_or_else(|| panic!("no {key}: {doc:?}"));
    let items = title.items.iter().filter(|item| item.kind == ItemKind::Subtitle);
    items.map(|item| item.stream.expect("a subtitle item names its stream")).collect()
}

/// Design part 10, a second hold for tracks (T36-R10): the hold after the copy shows no track, and once the film is
/// extracted its two English subtitle tracks hold the job a second time, at the gate, with the tracks' reason; the
/// second sheet shows both tracks. There a role for the title that was never extracted is refused with sentence 23
/// (T36-E21) and nothing changes; the approval with no answer files the job with both tracks.
#[test]
fn a_copy_job_with_two_english_subtitle_tracks_is_held_twice() {
    let h = two_subs_harness();
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    let first = document(&mut c, &id);
    assert_eq!(first.held, HeldAs::AfterCopy);
    assert!(subtitle_streams(&first, KEY).is_empty(), "no track is answered before the extraction");
    approve_titles(&mut c, &id, 0);
    wait_gate(&h, &id);
    let record = h.record(&id);
    let decision = common::title(&record, KEY).decision.clone().expect("the film was decided");
    assert_eq!(decision.subtitles.kept.len(), 2, "{:?}", decision.subtitles);
    assert!(decision.reviews.contains(&ReviewReason::SubtitleAmbiguous), "{:?}", decision.reviews);
    let second = document(&mut c, &id);
    assert_eq!(second.held, HeldAs::Gate);
    assert!(second.reasons.contains(&ReviewReason::SubtitleAmbiguous), "{:?}", second.reasons);
    assert_eq!(subtitle_streams(&second, KEY), [2, 3]);
    let holds = h.notifications().into_iter().filter(|sent| matches!(sent.event, NotifyEvent::NeedsReview { .. }));
    assert_eq!(holds.count(), 2, "held twice");

    // T36-E21: the title never extracted takes no role at this hold; nothing is fed, written or extracted.
    let lines = h.transitions(&id).len();
    let review = h.job_dir(&id).join("review.json");
    let saved = fs::read(&review).ok();
    let cut = json!({"title": 1, "role": "cut", "edition": "Extended Cut"});
    let both = json!({"titles": [{"title": 0, "role": "feature"}, cut]});
    let refused = c.err("review_action", json!({"job": id, "action": "approve", "overrides": both}));
    let never = "title 1 was not extracted from the copy: this version cannot extract it once the titles are chosen";
    assert_eq!(refused, never);
    h.settle();
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::DispositionGate });
    assert_eq!(h.transitions(&id).len(), lines, "a transition was fed");
    assert_eq!(fs::read(&review).ok(), saved, "review.json changed");
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));

    common::file_with_both_subtitles(&h, &id);
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    wait_filed(&h, &id);
    let record = h.record(&id);
    let film = common::title(&record, KEY);
    assert_eq!(film.decision.clone().unwrap().subtitles.kept.len(), 2);
    assert!(film.filed.is_some() && common::title(&record, CUT_KEY).filed.is_none());
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));
}

/// T36-R13: a copy with hash errors (`MSG:5079`) holds the job after its copy with `copy_hash_errors`, and the
/// extraction's verification keeps the reason, so the job is held again at the gate with it; its approval files it.
#[test]
fn a_copy_with_hash_errors_is_held_again_at_the_gate() {
    let h = copy_harness(Some("movie-direct-copy-hash"));
    let id = held_after_copy(&h, "movie-direct");
    let mut c = client(&h);
    let first = document(&mut c, &id);
    assert!(first.reasons.contains(&ReviewReason::CopyHashErrors), "{:?}", first.reasons);
    approve_titles(&mut c, &id, 0);
    wait_gate(&h, &id);
    assert_eq!(extractions(&h).len(), 1, "{:?}", extractions(&h));
    let gate = document(&mut c, &id);
    assert_eq!(gate.held, HeldAs::Gate);
    assert!(gate.reasons.contains(&ReviewReason::CopyHashErrors), "{:?}", gate.reasons);
    let held: Vec<Vec<ReviewReason>> = h.notifications().into_iter().filter_map(|sent| match sent.event {
        NotifyEvent::NeedsReview { reasons } => Some(reasons),
        _ => None,
    }).collect();
    assert_eq!(held.len(), 2, "{held:?}");
    assert!(held[1].contains(&ReviewReason::CopyHashErrors), "{held:?}");
    let record = h.record(&id);
    assert!(common::title(&record, KEY).rip_reviews.contains(&ReviewReason::CopyHashErrors));
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    wait_filed(&h, &id);
}

/// The input file of each remux (a mkvmerge run whose arguments hold `--track-order`), in order.
fn remux_inputs(h: &Harness) -> Vec<PathBuf> {
    let remuxes = h.spawns().into_iter().filter(|spawn| {
        let mkvmerge = spawn.program.file_stem().is_some_and(|stem| stem == "mkvmerge");
        mkvmerge && spawn.args.iter().any(|arg| arg == "--track-order")
    });
    remuxes.map(|spawn| PathBuf::from(spawn.args.last().cloned().unwrap_or_default())).collect()
}

/// Z20, T36-R15: a copy whose scan fails falls back to a direct rip of the plan's first title
/// (`direct_candidates_max` 1). The job is never held after a copy: the title is ripped from the disc into
/// `rip/<key>/`, held at the gate for the plan's own reasons as a Direct job is, and once approved filed from there;
/// nothing is extracted. The complete copy stays on staging with the rest of the job's data until the cleanup pass
/// deletes the job's folder after its retention.
#[test]
fn a_job_that_fell_back_is_filed_from_its_rip() {
    let mut settings = copy_only();
    settings["direct_candidates_max"] = json!(1);
    let h = harness_with(&[], Some("movie-direct-copy-scan-crash"), settings);
    h.insert("tok0", "movie-direct");
    let id = job_id(&h, "movie-direct");
    wait_gate(&h, &id);
    let mut c = client(&h);
    let doc = document(&mut c, &id);
    assert_eq!(doc.held, HeldAs::Gate);
    assert_eq!(doc.reasons, [ReviewReason::MultipleFeatures], "the copy plan's own reason");
    c.ok("review_action", json!({"job": id, "action": "approve"}));
    wait_filed(&h, &id);
    h.settle();
    let record = h.record(&id);
    let plan = record.plan.as_ref().unwrap();
    let keys: Vec<&str> = plan.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!((plan.mode, keys), (Mode::Direct, vec![KEY]));
    let passed = states(&h, &id);
    let at = |state: &State| passed.iter().position(|seen| seen == state).unwrap_or_else(|| panic!("{passed:?}"));
    let copied = at(&State::Copying);
    assert!(copied < at(&State::Planned { mode: Mode::Direct }), "{passed:?}");
    assert!(at(&State::Planned { mode: Mode::Direct }) < at(&State::Ripping), "{passed:?}");
    assert!(at(&State::Ejected { after_copy: false }) < at(&State::Filed), "{passed:?}");
    let after_copy = |state: &State| matches!(state, State::NeedsReview { held: Held::AfterCopy } | State::Extracting);
    assert!(!passed.iter().any(after_copy), "{passed:?}");
    let staged = h.staging().join(&id);
    let ripped = staged.join("rip").join(KEY).join("title_t00.mkv");
    assert!(ripped.is_file());
    assert_eq!(remux_inputs(&h), [ripped.clone()]);
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
    assert!(!staged.join("extract").exists());
    assert!(common::title(&record, KEY).filed.is_some());
    assert!(h.library().join(common::FINAL).is_file());

    // The copy stays while the job's retention runs, and goes with the job's folder after it.
    let copy = staged.join("backup").join("BDMV").join("index.bdmv");
    assert!(copy.is_file(), "the complete copy stays");
    let (filed_at, retention) = (record.filed_unix.unwrap(), 7 * 86_400);
    h.host().set_now_ms((filed_at + retention - 86_400) * 1000);
    h.run_cleanup();
    assert!(copy.is_file() && ripped.is_file(), "the pass deleted a job inside its retention");
    h.host().set_now_ms((filed_at + retention + 86_400) * 1000);
    h.run_cleanup();
    let deleted = format!("cleanup: {id}: deleted its staging folder");
    assert!(h.engine_log().contains(&deleted), "{}", h.engine_log());
    assert!(!staged.exists(), "the job's folder, the copy with it, is still on staging");
    assert!(h.library().join(common::FINAL).is_file(), "the filed file stays");
}

/// Waits until the job `id` exists and is held after its copy.
fn wait_held_after_copy(h: &Harness, id: &str) {
    let held = State::NeedsReview { held: Held::AfterCopy };
    h.wait("held after the copy", |h| h.job_ids().iter().any(|job| job == id) && h.record(id).state == held);
}

/// T36-R16, spec 10.4: a job held after its copy keeps neither the disc phase's token nor the file-phase slot. With
/// the first disc's job held, a second disc put in is copied and held in its turn; its approval is extracted and goes
/// through its file phase to its own hold at the gate (the synthetic disc has no identity) while the first job is
/// still held after its copy. The first job is then approved and filed.
#[test]
fn the_second_disc_rips_while_the_first_is_held_after_its_copy() {
    let h = copy_harness(None);
    let a = held_after_copy(&h, "movie-direct");
    h.scan_waits_for_lookups(false);
    h.remove("tok0");
    h.insert("tok0", SECOND);
    let b = job_id(&h, SECOND);
    wait_held_after_copy(&h, &b);
    let copies = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "backup")).count();
    assert_eq!(copies, 2, "the second disc was copied");
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
    let mut c = client(&h);
    approve_titles(&mut c, &b, 0);
    wait_gate(&h, &b);
    assert!(states(&h, &b).contains(&State::Inspecting), "{:?}", states(&h, &b));
    assert_eq!(h.record(&a).state, State::NeedsReview { held: Held::AfterCopy });
    assert!(!events(&h, &a).iter().any(|event| matches!(event, Event::ReviewApproved { .. })));
    let ran = extractions(&h);
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert!(ran[0].args.iter().any(|arg| arg.contains(&b)), "{ran:?}");
    approve_titles(&mut c, &a, 0);
    wait_filed(&h, &a);
    assert!(extract_dir(&h, &a, KEY).join("title_t00.mkv").is_file());
}
