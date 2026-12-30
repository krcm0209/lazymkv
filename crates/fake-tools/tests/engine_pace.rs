//! The expected times through the whole engine on stand-ins: when a disc is out of the drive and when its movie is in
//! the library, and `pace.json`, from which they are worked out. The harness's clock stands still at `START` but where
//! a test moves it, and no watchdog ends a run that a scenario lets hang.

mod common;

use std::fs;
use std::path::Path;

use common::{
    clock_at, copy_only, hold_without_watchdogs, logged_state, lose_at_spawn, sample, samples, seen, times,
    with_pace, with_samples, with_speeds, without_the_questions, Client,
};
use lazymkv_core::ipc::Envelope;
use lazymkv_core::pace::PaceKind;
use lazymkv_engine::testkit::Harness;
use lazymkv_platform::Reach;
use serde_json::{json, Value};

const DISC: &str = "movie-direct";
const KEY: &str = "t00-00800";
/// The recordings of a rip and of a remux in the job folder, as job.log names their runs.
const RIP: &str = "rip.txt";
const REMUX: &str = "remux-mkvmerge.txt";
const NONE_YET: &str = "No estimate yet.";

/// A harness on movie-direct with `variants` over it, whose hanging runs go on until the engine stops.
fn harness(variants: &[&str], settings: Value) -> Harness {
    let scenarios = [&[DISC], variants].concat();
    let h = Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, settings);
    hold_without_watchdogs(&h);
    h
}

/// With the evidence on, movie-direct's one sound track is decoded for it: `common::SPEEDS` has such a pass.
fn evidence_on() -> Value {
    json!({"keep_tuning_evidence": true})
}

fn id_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Puts `disc` into tok0 and waits until its job was in `state`.
fn insert_until(h: &Harness, disc: &str, state: &str) -> String {
    let id = id_of(h, disc);
    h.insert("tok0", disc);
    h.wait(state, |h| h.transitions(&id).iter().any(|line| line.new.as_str() == state));
    id
}

/// The next disc after the first one, whose lookups nothing answers.
fn next_disc(h: &Harness, disc: &str) -> String {
    h.scan_waits_for_lookups(false);
    h.insert("tok0", disc);
    h.deliver();
    id_of(h, disc)
}

/// Waits until job.log names the `count`th run of `recording`, and gives the job as a client sees it after that. The
/// engine has the news that the run's piece begins before the line is written, so it has taken the time of the
/// beginning when it answers the client, and the test may move the clock.
fn began(h: &Harness, id: &str, recording: &str, count: usize) -> Value {
    let line = format!("run {KEY}/{recording}: ");
    let runs = |h: &Harness| {
        let log = fs::read_to_string(h.job_dir(id).join("job.log")).unwrap_or_default();
        log.lines().filter(|said| said.starts_with(&line)).count()
    };
    h.wait(&line, |h| runs(h) == count);
    seen(h, id)
}

/// Waits until the recording of the rip of `movie-direct-rip-half` has its half. The count of a rip's time begins with
/// its first share. The engine is told of that one before the half is written, and has taken it when it answers a
/// client that comes later, so the test may move the clock.
fn half_ripped(h: &Harness, id: &str) {
    let path = h.job_dir(id).join(KEY).join(RIP);
    h.wait("half a rip", |_| fs::read_to_string(&path).is_ok_and(|said| said.contains("PRGV:0,32768,65536\n")));
    seen(h, id);
}

/// Waits until a client sees a time for the disc of `id`: the job as it sees it then.
fn with_a_disc_time(h: &Harness, id: &str) -> Value {
    h.wait("a disc time", |h| times(&seen(h, id)).0.is_some());
    seen(h, id)
}

/// Whether a push is an update of the job `id` in `state`.
fn is_in<'a>(id: &'a str, state: &'a str) -> impl Fn(&Envelope) -> bool + 'a {
    move |push| push.kind == "job_update" && push.payload["id"] == json!(id) && push.payload["state"]["state"] == state
}

/// The expected times of the updates of the job `id` among `pushes`.
fn told<'a>(pushes: &'a [Envelope], id: &str) -> Vec<(Option<u64>, Option<u64>, &'a str)> {
    let updates = pushes.iter().filter(|push| push.kind == "job_update" && push.payload["id"] == json!(id));
    updates.map(|push| times(&push.payload)).collect()
}

/// With nothing known of earlier discs, a rip's own speed gives the time of the disc, and nothing gives the other.
#[test]
fn the_first_film_shows_the_rip_s_own_time() {
    let h = harness(&["movie-direct-rip-half"], evidence_on());
    let id = insert_until(&h, DISC, "Ripping");
    assert_eq!(times(&began(&h, &id, RIP, 1)), (None, None, NONE_YET));
    half_ripped(&h, &id);
    clock_at(&h, 600);
    let job = with_a_disc_time(&h, &id);
    let words = "Disc out at about 00:20. No estimate yet for the library.";
    assert_eq!(times(&job), (Some(1200), None, words));
    assert!(!h.data().join("pace.json").exists());
}

#[test]
fn the_second_film_has_both_times_from_the_start() {
    let h = harness(&["movie-direct-hang"], evidence_on());
    with_pace(&h);
    let id = insert_until(&h, DISC, "Ripping");
    let words = "Disc out at about 01:00. In the library at about 01:50, if nothing has to be asked.";
    assert_eq!(times(&seen(&h, &id)), (Some(3600), Some(6600), words));
}

/// With the answers on what to keep and without the evidence, no pass over the movie's one sound track is to come.
#[test]
fn a_pass_that_is_skipped_is_not_counted() {
    let h = harness(&["movie-direct-hang"], json!({}));
    with_pace(&h);
    let id = insert_until(&h, DISC, "Ripping");
    let words = "Disc out at about 01:00. In the library at about 01:30, if nothing has to be asked.";
    assert_eq!(times(&seen(&h, &id)), (Some(3600), Some(5400), words));
}

/// A job from before the questions on what to keep makes the checksums of every sound track. Nothing is known here of a
/// pass for the evidence, so a job that counted one would have no library time.
#[test]
fn a_job_from_before_the_questions_counts_its_checksums() {
    let h = harness(&["movie-direct-hang"], json!({}));
    h.insert("tok0", DISC);
    h.run_until("Ripping");
    let id = id_of(&h, DISC);
    without_the_questions(&h, &id);
    with_speeds(&h, &[(PaceKind::Rip, 3600), (PaceKind::Checksums, 1200), (PaceKind::Remux, 1800)]);
    let words = "Disc out at about 01:00. In the library at about 01:50, if nothing has to be asked.";
    assert_eq!(times(&seen(&h, &id)), (Some(3600), Some(6600), words));
}

#[test]
fn a_job_behind_another_counts_it() {
    let h = harness(&["movie-direct-remux-hang"], evidence_on());
    with_pace(&h);
    let a = insert_until(&h, DISC, "Remuxing");
    let b = next_disc(&h, "disc-b");
    h.wait("the second disc out", |h| logged_state(h, &b) == "Ejected");
    let words = "In the library at about 00:30, if nothing has to be asked.";
    assert_eq!(times(&seen(&h, &a)), (None, Some(1800), words));
    let words = "In the library at about 01:20, if nothing has to be asked.";
    assert_eq!(times(&seen(&h, &b)), (None, Some(4800), words));
}

/// The share answers again before the second disc goes in, but the first job looks at it only when its timer says so,
/// which no timer of the harness does by itself.
#[test]
fn a_job_behind_a_waiting_job_has_no_time() {
    let h = harness(&["movie-direct-probe-error"], evidence_on());
    with_pace(&h);
    let staging = h.staging().display().to_string();
    let loss = lose_at_spawn(&h, &["-show_streams"]);
    h.insert("tok0", DISC);
    h.deliver();
    loss.lose(&h, &staging);
    let a = id_of(&h, DISC);
    h.wait("the wait for the share", |h| logged_state(h, &a) == "AwaitingShare");
    h.shares().set_reach(&staging, Reach::Reachable);
    let b = next_disc(&h, "disc-b");
    h.wait("the second disc out", |h| logged_state(h, &b) == "Ejected");
    assert_eq!(times(&seen(&h, &b)), (None, None, "No time yet: a job ahead of this one waits."));
    assert_eq!(times(&seen(&h, &a)), (None, None, "No time while it waits for a share that does not answer."));
}

/// A copy is followed by questions, so nothing is said of the library.
#[test]
fn a_copy_job_has_a_disc_time_only() {
    let h = harness(&["movie-direct-copy-plan", "movie-direct-copy"], copy_only());
    with_samples(&h, [sample(PaceKind::Copy, Some(1), 1)]);
    let mut c = Client::open(&h);
    c.snapshot();
    let id = common::held_after_copy(&h, DISC);
    let pushes = c.until("the copy", is_in(&id, "Copying"));
    let meta: Value = serde_json::from_slice(&fs::read(h.job_dir(&id).join("meta.json")).unwrap()).unwrap();
    // A second for each of the disc's 4267 bytes.
    let words = "Disc out at about 01:10. Then lazymkv needs your answers.";
    assert_eq!(told(&pushes, &id).last(), Some(&(meta["total_bytes"].as_u64(), None, words)));
    assert_eq!(times(&seen(&h, &id)), (None, None, "No time while it waits for your answers."));
}

/// A rip that a restart ended leaves no speed, and the next one counts from its own beginning.
#[test]
fn a_restart_leaves_no_sample_and_begins_the_piece_again() {
    let h = harness(&["movie-direct-rip-half"], evidence_on());
    let id = insert_until(&h, DISC, "Ripping");
    began(&h, &id, RIP, 1);
    half_ripped(&h, &id);
    clock_at(&h, 600);
    h.restart();
    // An engine that stops writes nothing more. `a_job_whose_disc_was_taken_out_waits_for_it` has the cancelled rip.
    assert!(!h.data().join("pace.json").exists());
    assert_eq!(times(&began(&h, &id, RIP, 2)), (None, None, NONE_YET));
    half_ripped(&h, &id);
    clock_at(&h, 720);
    let words = "Disc out at about 00:15. No estimate yet for the library.";
    assert_eq!(times(&with_a_disc_time(&h, &id)), (Some(840), None, words));
    assert!(!h.data().join("pace.json").exists());
}

#[test]
fn a_damaged_pace_json_is_dropped_and_replaced() {
    let h = harness(&[], evidence_on());
    let rip = json!({"kind": "rip", "drive": "tok0", "disc": "blu_ray", "size": 0, "ms": 3_600_000});
    let damaged = json!({"format": "lazymkv pace v1", "samples": [rip]});
    fs::write(h.data().join("pace.json"), damaged.to_string()).unwrap();
    h.restart();
    insert_until(&h, DISC, "Filed");
    let log = h.engine_log();
    let said = log.lines().filter_map(|line| line.split_once(' ')).filter(|(_, said)| said.starts_with("pace.json "));
    let said: Vec<&str> = said.map(|(_, said)| said).collect();
    assert!(said.len() == 1 && said[0].starts_with("pace.json is dropped"), "{log}");
    let kept: Vec<_> = samples(&h).into_iter().map(|sample| (sample.kind, sample.size)).collect();
    assert_eq!(kept, [PaceKind::Rip, PaceKind::Levels, PaceKind::Remux].map(|kind| (kind, Some(4096))));
}

/// A job is told of again when its time has moved by five minutes or more, and not before: each disc that goes in and
/// out makes the engine look at all the times. The evidence is off, since the end of its copy to the dataset gives the
/// job an update of its own.
#[test]
fn a_moved_estimate_is_told_once_and_a_still_one_is_not() {
    let h = harness(&["movie-direct-remux-hang"], json!({}));
    with_pace(&h);
    let a = insert_until(&h, DISC, "Remuxing");
    began(&h, &a, REMUX, 1);
    let mut c = Client::open(&h);
    c.snapshot();
    clock_at(&h, 600);
    let b = next_disc(&h, "disc-b");
    let pushes = c.until("the second disc out", is_in(&b, "Ejected"));
    assert_eq!(told(&pushes, &a), []);
    assert_eq!(times(&seen(&h, &a)).1, Some(1800));
    clock_at(&h, 2400);
    let third = next_disc(&h, "disc-c");
    let pushes = c.until("the third disc out", is_in(&third, "Ejected"));
    let words = "In the library at about 00:40, if nothing has to be asked.";
    assert_eq!(told(&pushes, &a), [(None, Some(2400), words)]);
}

/// The first progress of the job `id` in its `part` that is `fraction` done.
fn progress(c: &mut Client, id: &str, part: &str, fraction: f64) -> Value {
    let is_it = |push: &Envelope| {
        let payload = &push.payload;
        push.kind == "progress" && payload["part"] == part && payload["fraction"] == json!(fraction)
            && payload["job"] == json!(id)
    };
    c.until(part, is_it).pop().unwrap().payload
}

/// ffmpeg writes how far it is into a file, here half of the 1:59:10 of the title.
#[test]
fn the_levels_report_ffmpeg_s_progress() {
    let h = harness(&["movie-direct-levels-half"], evidence_on());
    let mut c = Client::open(&h);
    let id = insert_until(&h, DISC, "Inspecting");
    let told = progress(&mut c, &id, "levels", 0.5);
    assert_eq!((&told["step"], &told["title"]), (&json!("ExtractSubtitleEvidence"), &json!(KEY)));
}

/// The sound is decoded again when the proxy clips. That pass has less to do, so it says nothing of how long one takes.
#[test]
fn a_second_levels_pass_leaves_no_sample() {
    let h = harness(&["movie-direct-clip"], evidence_on());
    insert_until(&h, DISC, "Filed");
    let passes = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "-/filter_complex"));
    assert_eq!(passes.count(), 2);
    let kinds: Vec<PaceKind> = samples(&h).into_iter().map(|sample| sample.kind).collect();
    assert_eq!(kinds, [PaceKind::Rip, PaceKind::Levels, PaceKind::Remux]);
}

/// Each of the two subtitle tracks has two events. The reader has done the first track and one event of the second.
#[test]
fn the_reading_reports_its_events() {
    let h = harness(&["movie-direct-two-subs", "movie-direct-two-subs-half"], json!({}));
    let mut c = Client::open(&h);
    let id = insert_until(&h, DISC, "Inspecting");
    let told = progress(&mut c, &id, "reading", 0.75);
    assert_eq!((&told["step"], &told["title"]), (&json!("ExtractSubtitleEvidence"), &json!(KEY)));
}

/// A rip ends when its disc is taken out, and begins again when the disc comes back. The one that was ended says
/// nothing of how long a rip takes.
#[test]
fn a_job_whose_disc_was_taken_out_waits_for_it() {
    let h = harness(&["movie-direct-hang"], evidence_on());
    with_pace(&h);
    let id = insert_until(&h, DISC, "Ripping");
    let words = "Disc out at about 01:00. In the library at about 01:50, if nothing has to be asked.";
    assert_eq!(times(&began(&h, &id, RIP, 1)), (Some(3600), Some(6600), words));
    let mut c = Client::open(&h);
    c.snapshot();
    clock_at(&h, 600);
    h.remove("tok0");
    h.deliver();
    let waits = (None, None, "No time while it waits for its disc: put it in again.");
    c.until("the wait for the disc", |push| told(std::slice::from_ref(push), &id) == [waits]);
    h.insert("tok0", DISC);
    h.deliver();
    let words = "Disc out at about 01:10. In the library at about 02:00, if nothing has to be asked.";
    let again = (Some(4200), Some(7200), words);
    c.until("the times of the new rip", |push| told(std::slice::from_ref(push), &id) == [again]);
    assert_eq!(times(&began(&h, &id, RIP, 2)), again);
    // The levels' 20 minutes are the shortest of the speeds that were there.
    assert_eq!(samples(&h).iter().map(|sample| sample.ms).min(), Some(1_200_000));
}
