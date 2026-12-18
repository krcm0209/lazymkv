//! Whole jobs in whole-disc copy mode over the stand-ins (phase 3 design part 10, part 14.2 item 5; plan Task 13): a
//! film forced into copy mode is copied, scanned, ejected, held, answered, extracted and filed; a job held a second
//! time at the gate; a copy that fell back to a direct rip; and a second disc while the first is held after its copy.
//! Phase 4 pull request 4, Task 8 (design part 11): a TV disc with no planned title is copied, held, answered as a
//! show or as a film, extracted and filed; on a DVD it fails with the disc left in.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::{approve_titles, copy_only, held_after_copy, Client};
use lazymkv_clients::{record_url, season_url, TransportError};
use lazymkv_core::job::{Action, Event, FailureClass, Held, NotifyEvent, State};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::plan::tv::SeasonSession;
use lazymkv_core::plan::{Kind, KindSource, Mode, PlannedRole};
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

// Phase 4 pull request 4, Task 8: a TV disc copied whole is answered, extracted and filed (design part 11; T44-R19,
// T44-R21, T44-R23, T44-R24). Every name and ID is made up.

/// The show the disc's name finds (`tv-copy-plan`'s), whose episodes run 22 minutes.
const SKETCHES: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900221 };
/// A second made-up show, which nothing of the job holds until an approval names it.
const REVUE: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Tv, id: 900228 };
/// `REVUE`'s record: one season of four episodes.
const REVUE_RECORD: &str = r#"{"id":900228,"name":"Stand-in Revue","original_name":"Stand-in Revue",
    "first_air_date":"2016-04-05","original_language":"en","seasons":[{"season_number":1,"episode_count":4}],
    "external_ids":{"imdb_id":"tt0900228"}}"#;
/// `REVUE`'s season 1: four episodes of 22 minutes.
const REVUE_SEASON: &str = r#"{"season_number":1,"episodes":[
    {"episode_number":1,"name":"Curtain","runtime":22},{"episode_number":2,"name":"Encore","runtime":22},
    {"episode_number":3,"name":"Interval","runtime":22},{"episode_number":4,"name":"Finale","runtime":22}]}"#;
/// A made-up film of 22 minutes, for the job answered as a film.
const SHORT_FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900229 };
const SHORT_FILM_RECORD: &str = r#"{"id":900229,"title":"Stand-in Short","original_title":"Stand-in Short",
    "release_date":"2015-06-07","original_language":"en","runtime":22,"external_ids":{"imdb_id":"tt0900229"}}"#;
/// `SKETCHES`' show folder and file stem, as the Shows folder files them.
const SKETCHES_FOLDER: &str = "Stand-in Sketches (2014) {tmdb-900221}";
const SKETCHES_STEM: &str = "Stand-in Sketches (2014)";
/// The keys of the three titles of episode length, by scan title 0, 1 and 2. Their playlists (00803, 00801, 00802)
/// put title 1 first, so the suggestions are title 1, 2 and 0 as episodes 1, 2 and 3 (Review Focus 6).
const EPISODE_KEYS: [&str; 3] = ["t00-00803", "t01-00801", "t02-00802"];
/// The keys of the six clips of 11 minutes, scan titles 3 to 8: offered, never suggested, never extracted.
const CLIP_KEYS: [&str; 6] = ["t03-00011", "t04-00012", "t05-00013", "t06-00014", "t07-00015", "t08-00016"];
/// A made-up fingerprint of another disc of `SKETCHES`' season 1.
const ANOTHER_DISC: &str = "0E0E0E0E0E0E0E0E0E0E0E0E0E0E0E0E";

/// The TV disc of these tests planned and copied: `movie-direct`'s tools under `tv-copy-plan` (the scan of three
/// titles of 22 minutes, each two clips, and six clips of 11 minutes; the name that finds `SKETCHES`) and `tv-copy`
/// (the copy, its scan and the extractions of the three), with a Shows folder and `copy_only`'s settings.
fn tv_harness() -> Harness {
    let scenarios = ["movie-direct", "tv-copy-plan", "tv-copy"];
    Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, copy_only())
}

/// Inserts the TV disc, waits until it is held after its copy, and asserts the plan it was copied for: TV, in copy
/// mode, with no planned title, so every title the hold offers is not wanted until answered (T36-R8, T36-R20). The
/// job's ID.
fn tv_held(h: &Harness) -> String {
    let id = held_after_copy(h, "movie-direct");
    let record = h.record(&id);
    let plan = record.plan.as_ref().unwrap();
    assert_eq!((plan.kind, plan.mode), (Kind::Tv, Mode::Copy));
    let copied = "title confidence 0.60, 0 candidate titles (limit 0): whole-disc copy mode (6.3)";
    assert!(plan.evidence.sentences.iter().any(|sentence| sentence == copied), "{:?}", plan.evidence.sentences);
    let offered: Vec<&str> = plan.titles.iter().map(|title| title.key.as_str()).collect();
    assert_eq!(offered, [&EPISODE_KEYS[..], &CLIP_KEYS[..]].concat());
    assert!(plan.titles.iter().all(|title| title.role == PlannedRole::NotWanted), "{:?}", plan.titles);
    id
}

/// A title's episodes answer in season 1.
fn episode(title: u32, number: u32) -> serde_json::Value {
    json!({"title": title, "role": "episodes", "season": 1, "episodes": [number]})
}

/// The show, season 1 and the sheet's three suggestions: title 1 episode 1, title 2 episode 2, title 0 episode 3.
fn the_suggestions() -> serde_json::Value {
    json!({"identity": SKETCHES, "season": 1, "titles": [episode(1, 1), episode(2, 2), episode(0, 3)]})
}

/// Sends `approve` with `overrides` and gives the reply's error, or None for `ok`.
fn approve(c: &mut Client, id: &str, overrides: serde_json::Value) -> Option<String> {
    match c.request("review_action", json!({"job": id, "action": "approve", "overrides": overrides})) {
        lazymkv_core::ipc::Reply::Ok { .. } => None,
        lazymkv_core::ipc::Reply::Error { message, .. } => Some(message),
        other => panic!("{other:?}"),
    }
}

/// The keys of the titles extracted, by each extraction's folder, sorted.
fn extracted_keys(h: &Harness) -> Vec<String> {
    let folder = |spawn: &Spawn| {
        let last = PathBuf::from(spawn.args.last().cloned().unwrap_or_default());
        last.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    };
    let mut keys: Vec<String> = extractions(h).iter().map(folder).collect();
    keys.sort();
    keys
}

/// Every file below `dir`, its parts joined with '/', sorted.
fn files_under(dir: &Path) -> BTreeSet<String> {
    fn walk(root: &Path, dir: &Path, found: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, found);
            } else {
                let parts = path.strip_prefix(root).unwrap().components();
                let parts: Vec<String> = parts.map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
                found.insert(parts.join("/"));
            }
        }
    }
    let mut found = BTreeSet::new();
    walk(dir, dir, &mut found);
    found
}

/// Every file of the job folder and its bytes.
fn folder_bytes(h: &Harness, id: &str) -> BTreeMap<String, Vec<u8>> {
    let root = h.job_dir(id);
    files_under(&root).into_iter().map(|name| {
        let path = name.split('/').fold(root.clone(), |path, part| path.join(part));
        (name, fs::read(&path).unwrap())
    }).collect()
}

/// `SKETCHES`' file of season 1's `code` with TMDb's name of the episode, as the Shows folder holds it.
fn sketches_file(code: &str, name: &str) -> String {
    format!("{SKETCHES_FOLDER}/Season 01/{SKETCHES_STEM} - {code} - {name}.mkv")
}

/// The three files the suggestions file under the Shows folder.
fn three_episodes() -> BTreeSet<String> {
    let files = [("S01E01", "Sketch One"), ("S01E02", "Sketch Two"), ("S01E03", "Sketch Three")];
    files.into_iter().map(|(code, name)| sketches_file(code, name)).collect()
}

/// The stored session of `show`'s `season` as a `SeasonSession`.
fn stored_session(h: &Harness, show: i64, season: u32) -> SeasonSession {
    let path = h.data().join("sessions").join(format!("{show}-s{season:02}.json"));
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value.as_object_mut().unwrap().remove("format");
    serde_json::from_value(value).unwrap()
}

/// The (episode, title) entries `fingerprint` holds in `session`, sorted.
fn entries_of(session: &SeasonSession, fingerprint: &str) -> Vec<(u32, u32)> {
    let held = session.assigned.iter().filter(|entry| entry.fingerprint == fingerprint);
    let mut entries: Vec<(u32, u32)> = held.map(|entry| (entry.episode, entry.title)).collect();
    entries.sort_unstable();
    entries
}

/// How many times `url` was asked.
fn times(h: &Harness, url: &str) -> usize {
    h.http().requests().into_iter().filter(|(asked, _)| asked == url).count()
}

/// Each line's episodes by scan title, for the titles that have any, sorted by title.
fn suggested(doc: &ReviewDoc) -> Vec<(u32, Vec<u32>)> {
    let lines = doc.titles.iter().filter_map(|title| {
        let line = title.episode.as_ref()?;
        (!line.episodes.is_empty()).then(|| (title.scan_title, line.episodes.clone()))
    });
    let mut found: Vec<(u32, Vec<u32>)> = lines.collect();
    found.sort();
    found
}

/// Asserts that the job `id` was filed as the three suggestions: exactly the three titles of episode length were
/// extracted (no clip), the Shows folder holds exactly their three files, the Movies folder holds no file, and the
/// stored session of season 1 holds the disc's episodes 1 to 3 as titles 1, 2 and 0.
fn filed_as_the_three_episodes(h: &Harness, id: &str) {
    wait_filed(h, id);
    h.settle();
    assert_eq!(extracted_keys(h), EPISODE_KEYS);
    for key in CLIP_KEYS {
        assert!(!extract_dir(h, id, key).exists(), "{key} was extracted");
        assert_eq!(common::title(&h.record(id), key).attempts, 0, "{key}");
    }
    assert_eq!(files_under(&h.shows()), three_episodes());
    assert_eq!(files_under(h.library()), BTreeSet::new(), "a file under the Movies folder");
    let session = stored_session(h, SKETCHES.id, 1);
    assert_eq!(entries_of(&session, &h.fingerprint("movie-direct")), [(1, 1), (2, 2), (3, 0)]);
}

/// Design part 11 (T44-R16 to R18, R23), Review Focus 6: a TV disc whose three titles of episode length are each a
/// play-all of two clips is planned as TV with no title, so it is copied whole, its copy scanned, the disc ejected and
/// the job held after its copy. The sheet for the show the name finds and season 1 is a show's: the suggestions follow
/// the playlists (title 1, 2, then 0 as episodes 1 to 3) and no clip is suggested. The approval with the show, season
/// 1 and the three suggestions extracts exactly those three titles, files S01E01 to S01E03 under the Shows folder and
/// stores the session with three episodes; the clips are never extracted.
#[test]
fn a_tv_disc_copied_whole_is_answered_with_its_suggestions_extracted_and_filed() {
    let h = tv_harness();
    let id = tv_held(&h);
    assert_eq!(h.ejector().calls(), ["tok0"]);
    let sent: Vec<NotifyEvent> = h.notifications().into_iter().map(|sent| sent.event).collect();
    assert!(sent.contains(&NotifyEvent::DiscDone), "{sent:?}");
    assert!(extractions(&h).is_empty(), "nothing is extracted before the answer");
    let mut c = client(&h);
    let asked = json!({"job": id, "identity": SKETCHES, "season": 1});
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", asked)).unwrap();
    assert_eq!(doc.held, HeldAs::AfterCopy);
    assert!(doc.tv && doc.show.is_some(), "{doc:?}");
    assert_eq!(suggested(&doc), [(0, vec![3]), (1, vec![1]), (2, vec![2])]);
    assert_eq!(doc.titles.len(), 9, "every title of the copy is offered");
    let listed = &doc.show.as_ref().unwrap().listed;
    let names: Vec<Option<&str>> = listed.iter().take(3).map(|episode| episode.name.as_deref()).collect();
    assert_eq!(names, [Some("Sketch One"), Some("Sketch Two"), Some("Sketch Three")], "the season's names");

    assert_eq!(approve(&mut c, &id, the_suggestions()), None);
    filed_as_the_three_episodes(&h, &id);
    let record = h.record(&id);
    for key in EPISODE_KEYS {
        assert!(common::title(&record, key).filed.is_some(), "{key}");
    }
    let log = fs::read_to_string(h.job_dir(&id).join("job.log")).unwrap();
    for key in CLIP_KEYS {
        let line = format!("{key}: not wanted; nothing is filed for it and it was never extracted from the copy");
        assert_eq!(log.matches(&line).count(), 1, "{log}");
    }
    let plan = record.plan.as_ref().unwrap();
    assert_eq!((plan.kind, plan.mode), (Kind::Tv, Mode::Copy));
}

/// Phase 4 design part 8.2 at a hold after the copy (T44-R18): the sheet asked with the show and season 1 is built
/// with the stored sessions and the show's record. Another disc holds episodes 1 to 3 of the season, so the
/// suggestions start at 4 and carry TMDb's names. The job's lookups hold the show's record and season 1, so the sheet
/// asks TMDb for nothing; nothing is written to the job folder.
#[test]
fn the_sheet_of_a_shows_copy_hold_is_built_with_the_stored_sessions_and_the_fetched_record() {
    let h = tv_harness();
    let mut earlier = SeasonSession::new(SKETCHES.id, 1, Some(6));
    lazymkv_core::plan::tv::assign(&mut earlier, ANOTHER_DISC, &[(1, 0), (2, 1), (3, 2)]);
    let mut stored = serde_json::to_value(&earlier).unwrap();
    stored.as_object_mut().unwrap().insert("format".to_string(), json!("lazymkv session v1"));
    fs::create_dir_all(h.data().join("sessions")).unwrap();
    fs::write(h.data().join("sessions").join(format!("{}-s01.json", SKETCHES.id)), stored.to_string()).unwrap();
    let id = tv_held(&h);
    let asked_before = h.http().requests().len();
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let asked = json!({"job": id, "identity": SKETCHES, "season": 1});
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", asked)).unwrap();
    let show = doc.show.as_ref().expect("a show's sheet");
    assert_eq!((show.season, show.start, show.after), (Some(1), 4, Some(3)));
    assert_eq!(show.listed.len(), 6, "{:?}", show.listed);
    assert_eq!(suggested(&doc), [(0, vec![6]), (1, vec![4]), (2, vec![5])]);
    let file_of = |number: u32| {
        let title = doc.titles.iter().find(|title| title.scan_title == number).unwrap();
        title.episode.as_ref().and_then(|line| line.file.clone()).unwrap_or_default()
    };
    assert!(file_of(1).ends_with(&format!("{SKETCHES_STEM} - S01E04 - Sketch Four.mkv")), "{}", file_of(1));
    assert_eq!(h.http().requests().len(), asked_before, "the sheet asked TMDb again");
    h.settle();
    assert_eq!(folder_bytes(&h, &id), before, "the sheet wrote to the job folder");
}

/// Z4-31 and T43-R14 at a hold after the copy: the sheet asked for a show the job does not hold is built with that
/// show's record and season, fetched for it: its lines carry the show's names. Nothing is written to the job folder,
/// and the approval that follows takes the record held in memory without asking TMDb again.
#[test]
fn the_sheet_of_a_shows_copy_hold_asked_for_another_show_is_built_with_the_fetched_record() {
    let h = tv_harness();
    let id = tv_held(&h);
    h.http().answer(&record_url(REVUE), 200, REVUE_RECORD.as_bytes());
    h.http().answer(&season_url(REVUE.id, 1), 200, REVUE_SEASON.as_bytes());
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id, "identity": REVUE, "season": 1})))
        .unwrap();
    assert_eq!((times(&h, &record_url(REVUE)), times(&h, &season_url(REVUE.id, 1))), (1, 1));
    let show = doc.show.as_ref().expect("a show's sheet");
    let names: Vec<Option<&str>> = show.listed.iter().map(|episode| episode.name.as_deref()).collect();
    assert_eq!(names, [Some("Curtain"), Some("Encore"), Some("Interval"), Some("Finale")]);
    assert_eq!(suggested(&doc), [(0, vec![3]), (1, vec![1]), (2, vec![2])]);
    h.settle();
    assert_eq!(folder_bytes(&h, &id), before, "the sheet wrote to the job folder");
    let overrides = json!({"identity": REVUE, "season": 1, "titles": [episode(1, 1), episode(2, 2), episode(0, 3)]});
    assert_eq!(approve(&mut c, &id, overrides), None);
    assert_eq!((times(&h, &record_url(REVUE)), times(&h, &season_url(REVUE.id, 1))), (1, 1), "asked again");
    wait_filed(&h, &id);
    assert_eq!(extracted_keys(&h), EPISODE_KEYS);
}

/// T43-R13 and T44-R19 at a hold after the copy: an approval names a show the job does not hold, season 1 and two
/// episodes. The show's record and season are fetched, the answers are checked against that show's sheet, and
/// `review.json` saves them with every other offered title not wanted; only the two titles are extracted and filed.
#[test]
fn an_approval_at_a_shows_copy_hold_fetches_the_show_and_saves_every_other_title_not_wanted() {
    let h = tv_harness();
    let id = tv_held(&h);
    h.http().answer(&record_url(REVUE), 200, REVUE_RECORD.as_bytes());
    h.http().answer(&season_url(REVUE.id, 1), 200, REVUE_SEASON.as_bytes());
    let mut c = client(&h);
    let overrides = json!({"identity": REVUE, "season": 1, "titles": [episode(1, 1), episode(2, 2)]});
    assert_eq!(approve(&mut c, &id, overrides), None);
    assert_eq!((times(&h, &record_url(REVUE)), times(&h, &season_url(REVUE.id, 1))), (1, 1));
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(h.job_dir(&id).join("review.json")).unwrap()).unwrap();
    let ignored = |title: u32| json!({"title": title, "role": "ignored"});
    let titles: Vec<serde_json::Value> = (0..9)
        .map(|title| match title {
            1 => episode(1, 1),
            2 => episode(2, 2),
            other => ignored(other),
        })
        .collect();
    assert_eq!(saved["overrides"]["titles"], json!(titles));
    assert_eq!((&saved["overrides"]["identity"], &saved["overrides"]["season"]), (&json!(REVUE), &json!(1)));
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(extracted_keys(&h), ["t01-00801", "t02-00802"]);
    let folder = "Stand-in Revue (2016) {tmdb-900228}/Season 01/Stand-in Revue (2016)";
    let filed: BTreeSet<String> =
        [format!("{folder} - S01E01 - Curtain.mkv"), format!("{folder} - S01E02 - Encore.mkv")].into();
    assert_eq!(files_under(&h.shows()), filed);
}

/// Sentence 27 (T43-R13) at a hold after the copy: TMDb does not answer for the show an approval names. The approval
/// is refused, the job stays held after its copy, nothing is extracted and nothing is written to the job folder.
#[test]
fn an_approval_at_a_shows_copy_hold_whose_show_tmdb_does_not_answer_for_is_refused_and_nothing_is_saved() {
    let h = tv_harness();
    let id = tv_held(&h);
    h.http().fail(&record_url(REVUE), TransportError::Timeout);
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let overrides = json!({"identity": REVUE, "season": 1, "titles": [episode(1, 1), episode(2, 2)]});
    let refused = approve(&mut c, &id, overrides);
    let sentence = "TMDb did not answer (no answer within 10 s), so tv 900228 could not be checked; nothing was \
                    changed";
    assert_eq!(refused.as_deref(), Some(sentence));
    h.settle();
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::AfterCopy });
    assert_eq!(folder_bytes(&h, &id), before);
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
}

/// T44-R20 and T44-R21 through the engine: at a show's copy hold, answers with no title answer (none at all, or the
/// show and season alone, as the guided questions could send them), answers that want no title, and a track answer are
/// each refused with their sentence; the job stays held after its copy, nothing is extracted and nothing is written to
/// the job folder.
#[test]
fn answers_a_shows_copy_hold_cannot_take_are_refused_and_nothing_is_saved() {
    let h = tv_harness();
    let id = tv_held(&h);
    let before = folder_bytes(&h, &id);
    let mut c = client(&h);
    let no_title = format!("job {id} is held after its copy: say which titles to extract (review {id})");
    let refused = c.err("review_action", json!({"job": id, "action": "approve"}));
    assert_eq!(refused, no_title);
    assert_eq!(approve(&mut c, &id, json!({"identity": SKETCHES, "season": 1})), Some(no_title));
    let none_wanted: Vec<serde_json::Value> = (0..9).map(|title| json!({"title": title, "role": "ignored"})).collect();
    let nothing = "the answers leave no title to extract: give at least one title a role, or discard the job";
    let overrides = json!({"identity": SKETCHES, "season": 1, "titles": none_wanted});
    assert_eq!(approve(&mut c, &id, overrides).as_deref(), Some(nothing));
    let mut track = the_suggestions();
    track["subtitles"] = json!([{"title": 1, "stream": 2, "action": "drop"}]);
    let tracks = format!("job {id} is held after its copy: its tracks are answered once its titles are extracted");
    assert_eq!(approve(&mut c, &id, track), Some(tracks));
    h.settle();
    assert_eq!(h.record(&id).state, State::NeedsReview { held: Held::AfterCopy });
    assert_eq!(folder_bytes(&h, &id), before);
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
}

/// Review Focus 5 (T36-R28, T44-R23): the engine stops once the approval of the show's three episodes is persisted,
/// before the extraction's space check runs. The saved answers are read back after the restart, and exactly the
/// three answered titles are extracted and filed.
#[test]
fn a_restart_between_a_shows_approval_and_the_extraction_extracts_the_same_three_titles() {
    let h = tv_harness();
    let id = tv_held(&h);
    let mut c = client(&h);
    h.stop_at_event(|event| matches!(event, Event::ReviewApproved { .. }));
    c.send("review_action", json!({"job": id, "action": "approve", "overrides": the_suggestions()}));
    h.stopped_at_event("ReviewApproved");
    drop(c);
    let last = h.transitions(&id).pop().unwrap();
    assert!(matches!(last.event, Some(Event::ReviewApproved { .. })), "{last:?}");
    assert_eq!((&last.new, &last.actions), (&State::Extracting, &vec![Action::CheckSpace]));
    assert!(extractions(&h).is_empty(), "{:?}", extractions(&h));
    assert!(h.job_dir(&id).join("review.json").is_file(), "the approval saved its answers");
    h.restart();
    filed_as_the_three_episodes(&h, &id);
}

/// Phase 4 design part 8.4 at a hold after the copy (T44-R16): the same TV job answered as a film, a made-up film of
/// 22 minutes with title 1 its film, extracts title 1 alone and files one film under the Movies folder and nothing
/// under the Shows folder.
#[test]
fn a_tv_disc_copied_whole_and_answered_as_a_film_files_one_film() {
    let h = tv_harness();
    let id = tv_held(&h);
    h.http().answer(&record_url(SHORT_FILM), 200, SHORT_FILM_RECORD.as_bytes());
    let mut c = client(&h);
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": id, "identity": SHORT_FILM}))).unwrap();
    assert!(!doc.tv && doc.show.is_none(), "a film's copy sheet: {doc:?}");
    let overrides = json!({"identity": SHORT_FILM, "titles": [{"title": 1, "role": "feature"}]});
    assert_eq!(approve(&mut c, &id, overrides), None);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(extracted_keys(&h), ["t01-00801"]);
    let film = "Stand-in Short (2015) {tmdb-900229}/Stand-in Short (2015) {tmdb-900229} - 1080p.mkv";
    assert_eq!(files_under(h.library()), BTreeSet::from([film.to_string()]));
    assert_eq!(files_under(&h.shows()), BTreeSet::new(), "a file under the Shows folder");
    let plan = h.record(&id).plan.clone().unwrap();
    assert_eq!((plan.kind, plan.kind_source), (Kind::Movie, KindSource::Owner));
}

/// T44-R24 (T36-R25): a DVD is still never copied. The same kind of plan on a DVD scan (TV by the name's season
/// marker, with only clips of 11 minutes, so no title) fails as Unknown from Copying with sentence 22; nothing is
/// copied and the disc is left in.
#[test]
fn a_tv_plan_with_no_title_on_a_dvd_fails_with_the_disc_left_in() {
    let scenarios = ["movie-direct", "tv-copy-plan", "tv-copy-dvd"];
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, copy_only());
    h.insert("tok0", "movie-direct");
    let id = job_id(&h, "movie-direct");
    h.wait("Failed", |h| ["Failed", "NeedsReview", "Filed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    let record = h.record(&id);
    let plan = record.plan.as_ref().unwrap();
    assert_eq!((plan.kind, plan.mode, plan.titles.len()), (Kind::Tv, Mode::Copy, 0));
    assert_eq!(record.state, State::Failed { class: FailureClass::Unknown, from: Box::new(State::Copying) });
    let dvd = "a DVD is not copied whole, and the plan has no title to rip directly: the disc is left in";
    assert_eq!(record.message.as_deref(), Some(dvd));
    let copies = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "backup")).count();
    assert_eq!(copies, 0, "no copy");
    assert!(!h.staging().join(&id).join("backup").exists(), "no copy folder");
    assert!(h.ejector().calls().is_empty(), "the disc is left in");
}
