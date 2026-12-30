//! The expected times as the owner thread keeps and sends them, over scripted steps. The clock stands still at the
//! start of the harness's, 2026-10-24 00:00 in local time, but where a test sets it.

use super::*;
use crate::steps::News;
use crate::pace::tests::{plan_of, record_of, scan_text};
use lazymkv_core::pace::{Pace, PaceKind, Sample, Work};
use lazymkv_core::plan::tv::DiscFormat;
use serde_json::Value;

const START: u64 = 1_792_800_000;
const RIP: u64 = 3600;
const REMUX: u64 = 1800;
const LEVELS: u64 = 1200;

/// Every job here has the disc of `movie-direct`: one film of 4096 bytes with one sound track. No pass is due on it.
const KEY: &str = "t00-00800";

/// How often a step here looks whether it was cancelled.
const LOOK: Duration = Duration::from_millis(10);

/// The most a test or a step here waits for the other, so that a test that fails does not hang.
fn longest() -> Duration {
    Duration::from_secs(20) * crate::testkit::ci_factor()
}

/// The test's hold on a step that runs. The step ends when it is dropped.
struct Held {
    tell: Sender<f64>,
    told: Receiver<()>,
}

impl Held {
    /// The step reports `fraction`. The owner has it in its inbox when this returns.
    fn report(&self, fraction: f64) {
        self.tell.send(fraction).unwrap();
        self.told.recv_timeout(longest()).unwrap();
    }
}

/// A step that the test holds, and that then gives `event`. It ends by itself when it is cancelled.
fn held_step(event: Option<Event>) -> (Held, StepScript) {
    let ((tell, fractions), (say, told)) = (channel::<f64>(), channel::<()>());
    let work = move |cancel: &CancelToken, progress: &(dyn Fn(Option<&str>, f64) + Sync)| {
        while !cancel.is_cancelled() {
            match fractions.recv_timeout(LOOK) {
                Ok(fraction) => {
                    progress(Some(KEY), fraction);
                    let _ = say.send(());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return StepResult { event, message: None },
            }
        }
        StepResult { event: None, message: None }
    };
    (Held { tell, told }, StepScript::Does(Box::new(work)))
}

/// A step that waits for its cancel, says so on the receiver, and then goes on as `held_step`, whatever its token says.
fn deaf_step(event: Event) -> (Receiver<()>, Held, StepScript) {
    let (say, is_cancelled) = channel::<()>();
    let (held, step) = held_step(Some(event));
    let StepScript::Does(rest) = step else { unreachable!() };
    let work = move |cancel: &CancelToken, progress: &(dyn Fn(Option<&str>, f64) + Sync)| {
        let until = Instant::now() + longest();
        while !cancel.is_cancelled() && Instant::now() < until {
            std::thread::sleep(LOOK);
        }
        let _ = say.send(());
        rest(&CancelToken::default(), progress)
    };
    (is_cancelled, held, StepScript::Does(Box::new(work)))
}

fn work(kind: PaceKind) -> Work {
    Work { kind, title: Some(KEY.to_string()), size: Some(4096) }
}

/// Writes the speeds of a disc of 4096 bytes: a rip in tok0, a levels pass and a remux.
fn write_speeds(h: &Harness) {
    let mut pace = Pace::default();
    for (kind, seconds) in [(PaceKind::Rip, RIP), (PaceKind::Levels, LEVELS), (PaceKind::Remux, REMUX)] {
        let read = kind == PaceKind::Rip;
        let (drive, disc) = (read.then(|| "tok0".to_string()), read.then_some(DiscFormat::BluRay));
        assert!(pace.add(Sample { kind, drive, disc, size: Some(4096), ms: seconds * 1000 }));
    }
    fs::write(h.data().join("pace.json"), serde_json::to_vec(&pace).unwrap()).unwrap();
}

fn speeds(h: &Harness) -> Vec<Sample> {
    Pace::read(&fs::read(h.data().join("pace.json")).unwrap()).unwrap().samples
}

/// Writes the folder of a job in `state`, made at `created`, for the next start of the engine.
fn write_job(h: &Harness, id: &str, created: u64, state: State) {
    write_job_of(h, id, "ABC", created, state);
}

fn write_job_of(h: &Harness, id: &str, fingerprint: &str, created: u64, state: State) {
    let own = fs::read_to_string(h.data().join("settings.json")).unwrap();
    let (settings, _) = Settings::from_json(&own).unwrap();
    let scan = scan_text("movie-direct");
    let mut record = record_of(plan_of(&scan, &settings));
    (record.id, record.created_unix, record.state) = (id.to_string(), created, state);
    record.fingerprint = fingerprint.to_string();
    fs::create_dir_all(h.job_dir(id)).unwrap();
    for (name, text) in [
        ("settings.json", own),
        ("scan.txt", scan),
        ("meta.json", json!({"volume_label": "SYNTHETIC_MOVIE", "total_bytes": 5000}).to_string()),
        ("state.json", serde_json::to_string(&record).unwrap()),
    ] {
        fs::write(h.job_dir(id).join(name), text).unwrap();
    }
}

/// A harness with the speeds and one job for each state, `a-1`, `b-1` and so on, the first made first.
fn started(script: Vec<(&'static str, StepScript)>, states: &[State]) -> Harness {
    let h = Harness::new_scripted(script, json!({}));
    write_speeds(&h);
    for (at, state) in states.iter().enumerate() {
        write_job(&h, ["a-1", "b-1", "c-1"][at], at as u64 + 1, state.clone());
    }
    h.restart();
    h
}

/// A harness with the speeds and one job of the disc in tok0, in `state` and as `edit` leaves it, with its ID.
fn started_with_disc(
    script: Vec<(&'static str, StepScript)>,
    state: State,
    edit: impl Fn(&mut JobRecord),
) -> (Harness, String) {
    let script = [("RunScan", StepScript::Hang)].into_iter().chain(script).collect();
    let h = Harness::new_scripted(script, json!({}));
    let id = id_of(&h, "disc-a");
    h.insert("tok0", "disc-a");
    h.wait("RunScan", |h| called(h, "RunScan"));
    write_speeds(&h);
    h.stop();
    write_job_of(&h, &id, &h.fingerprint("disc-a"), 1, state);
    let mut record = h.record(&id);
    edit(&mut record);
    fs::write(h.job_dir(&id).join("state.json"), serde_json::to_string(&record).unwrap()).unwrap();
    h.restart();
    (h, id)
}

fn called(h: &Harness, step: &str) -> bool {
    h.steps().calls().iter().any(|call| call == step)
}

/// The two times and the words of a job's summary.
fn times(summary: &Value) -> (Option<u64>, Option<u64>, &str) {
    let unix = |key: &str| summary.get(key).and_then(Value::as_u64);
    let words = summary.get("expected").and_then(Value::as_str).unwrap_or("");
    (unix("expected_disc_out_unix"), unix("expected_in_library_unix"), words)
}

impl Peer {
    fn progress(&mut self, wanted: impl Fn(&Value) -> bool) -> Value {
        self.until(|line| line["type"] == json!("progress") && wanted(&line["payload"]))["payload"].take()
    }
}

/// Whether the summary is of a job in `state`.
fn is_in(state: &'static str) -> impl Fn(&Value) -> bool {
    move |summary| summary["state"]["state"] == json!(state)
}

/// A decision that the user is asked about.
fn held() -> Event {
    Event::DecisionDone {
        disposition: lazymkv_core::decision::Disposition::NeedsReview,
        reasons: vec![ReviewReason::CommentaryDetected],
        has_path: true,
    }
}

const EJECTED: State = State::Ejected { after_copy: false };

/// A job that is filed keeps its place until after its own update. The one behind it is told nothing in between, when
/// its time could not be known.
#[test]
fn a_filed_job_tells_the_one_behind_it_no_wrong_time_first() {
    let (file, filing) = held_step(Some(Event::FileDone));
    let h = started(vec![("File", filing), ("Probe", StepScript::Hang)], &[State::Verified, EJECTED]);
    h.wait("File", |h| called(h, "File"));
    let mut peer = Peer::open(&h);
    let library = Some(START + REMUX);
    let words = "In the library at about 00:30, if nothing has to be asked.";
    assert_eq!(times(&peer.shown("b-1")), (None, library, words));
    drop(file);
    let seen = peer.updates("b-1", is_in("Inspecting"));
    assert_eq!(seen.iter().map(times).collect::<Vec<_>>(), [(None, library, words)]);
}

/// A job that is held gives its place back after its own update. The one behind it never hears that it waits for it,
/// and hears of its new time once.
#[test]
fn a_held_job_tells_the_one_behind_it_no_wrong_time_first() {
    let (decide, deciding) = held_step(Some(held()));
    let script = vec![("Probe", ok(Event::ProbeDone)), ("Decide", deciding), ("Probe", StepScript::Hang)];
    let h = started(script, &[State::Inspecting, EJECTED, EJECTED]);
    h.wait("Decide", |h| called(h, "Decide"));
    let mut peer = Peer::open(&h);
    let shown = peer.until(|line| line["type"] == json!("snapshot"));
    let library = |at: usize| times(&shown["payload"]["jobs"][at]).1;
    assert_eq!([0, 1, 2].map(library), [1, 2, 3].map(|films| Some(START + films * REMUX)));
    drop(decide);
    // The last one is not touched by the grant, so it hears of its time alone.
    let last = peer.updates("c-1", |_| true);
    assert_eq!(last.iter().map(|update| times(update).1).collect::<Vec<_>>(), [Some(START + 2 * REMUX)]);
    let mut again = Peer::open(&h);
    let shown = again.until(|line| line["type"] == json!("snapshot"));
    let job = |at: usize| times(&shown["payload"]["jobs"][at]);
    assert_eq!(job(0), (None, None, "No time while it waits for your answers."));
    assert_eq!((job(1).1, job(2).1), (Some(START + REMUX), Some(START + 2 * REMUX)));
}

/// The same for the middle job, which gets the place: its update as it begins has the new time already.
#[test]
fn the_next_job_begins_with_its_new_time() {
    let (decide, deciding) = held_step(Some(held()));
    let script = vec![("Probe", ok(Event::ProbeDone)), ("Decide", deciding), ("Probe", StepScript::Hang)];
    let h = started(script, &[State::Inspecting, EJECTED]);
    h.wait("Decide", |h| called(h, "Decide"));
    let mut peer = Peer::open(&h);
    // Until the snapshot is there the owner has no client to tell.
    peer.shown("b-1");
    drop(decide);
    let seen = peer.updates("b-1", is_in("Inspecting"));
    assert_eq!(seen.iter().map(|update| times(update).1).collect::<Vec<_>>(), [Some(START + REMUX)]);
}

/// A job whose disc has just come out is not in the line yet when its update goes out.
#[test]
fn a_disc_that_comes_out_leaves_the_library_time_as_it_is() {
    let (eject, ejecting) = held_step(Some(Event::Ejected));
    let script = vec![("Eject", ejecting), ("Probe", StepScript::Hang)];
    let read = |record: &mut JobRecord| record.titles[0].verified = true;
    let (h, a) = started_with_disc(script, State::RipVerified { after_copy: false }, read);
    h.wait("Eject", |h| called(h, "Eject"));
    let mut peer = Peer::open(&h);
    let library = Some(START + REMUX);
    assert_eq!(times(&peer.shown(&a)).1, library);
    // The drive says that it is empty before the step says that it is done: the job does not wait for its disc.
    h.remove("tok0");
    h.settle();
    assert_eq!(times(&Peer::open(&h).shown(&a)).1, library);
    drop(eject);
    let seen = peer.updates(&a, is_in("Inspecting"));
    let states: Vec<&Value> = seen.iter().map(|update| &update["state"]["state"]).collect();
    assert_eq!(states, ["Ejected", "Inspecting"]);
    assert!(seen.iter().all(|update| times(update).1 == library), "{seen:?}");
}

/// A job that lost a title gets no movie into the library, and one without its disc waits for it.
#[test]
fn a_lost_title_and_a_disc_that_is_out_are_said() {
    let lost = |record: &mut JobRecord| record.titles[0].read_failures = 2;
    let (h, a) = started_with_disc(vec![("RipTitle", StepScript::Hang)], State::Ripping, lost);
    h.wait("RipTitle", |h| called(h, "RipTitle"));
    let mut peer = Peer::open(&h);
    let words = "Disc out at about 00:00. No estimate yet for the library.";
    assert_eq!(times(&peer.shown(&a)), (Some(START), None, words));
    h.remove("tok0");
    h.deliver();
    let seen = peer.updates(&a, |_| true);
    assert_eq!(times(&seen[0]), (None, None, "No time while it waits for its disc: put it in again."));
}

/// KP5-E12: a disc that is put in again while another job has the drive waits for that job, so nobody is asked to put
/// it in. Taken out once more, it is asked for again.
#[test]
fn a_disc_that_is_back_waits_for_the_drive() {
    let hang = |step| (step, StepScript::Hang);
    let script = vec![hang("RipTitle"), hang("RunScan"), hang("RipTitle")];
    let (h, a) = started_with_disc(script, State::Ripping, |_| {});
    h.wait("RipTitle", |h| called(h, "RipTitle"));
    h.insert("tok1", "disc-b");
    let is_queued = |h: &Harness, drive: &str, disc: &str| {
        h.drives_json()["drives"][drive] == json!({"fingerprint": h.fingerprint(disc), "handled": false})
    };
    h.wait("the other disc", |h| is_queued(h, "tok1", "disc-b"));
    let mut peer = Peer::open(&h);
    peer.shown(&a);
    h.remove("tok0");
    h.wait("the job of the other disc", |h| h.job_ids().len() == 2);
    let out = "No time while it waits for its disc: put it in again.";
    let back = "No time while it waits for the disc in the drive.";
    let shown = |h: &Harness| times(&Peer::open(h).shown(&a)).2.to_string();
    assert_eq!(shown(&h), out);
    h.insert("tok0", "disc-a");
    h.wait("the disc in line", |h| is_queued(h, "tok0", "disc-a"));
    assert_eq!(shown(&h), back);
    h.remove("tok0");
    h.wait("an empty drive", |h| h.drives_json()["drives"]["tok0"]["fingerprint"] == json!(null));
    assert_eq!(shown(&h), out);
    h.insert("tok0", "disc-a");
    h.wait("the disc in line again", |h| is_queued(h, "tok0", "disc-a"));
    h.remove("tok1");
    h.deliver();
    // The client that was there all the time heard of each change, once.
    let seen = peer.updates(&a, |update| times(update).0.is_some());
    let words = "Disc out at about 01:00. In the library at about 01:30, if nothing has to be asked.";
    assert_eq!(seen.iter().map(|update| times(update).2).collect::<Vec<_>>(), [out, back, out, back, words]);
}

/// The news of the step that runs move the times. `part` says which pass the fraction is of.
#[test]
fn the_news_and_the_fractions_make_the_times() {
    let (step, passes) = held_step(None);
    let script =
        vec![("Probe", ok(Event::ProbeDone)), ("ExtractSubtitleEvidence", passes), ("Decide", StepScript::Hang)];
    let h = started(script, &[State::Inspecting]);
    h.wait("the passes", |h| called(h, "ExtractSubtitleEvidence"));
    let mut peer = Peer::open(&h);
    assert_eq!(times(&peer.shown("a-1")).1, Some(START + REMUX));
    // A pass that nobody expected.
    h.pace_news("a-1", 0, News::Began(work(PaceKind::Levels)));
    let seen = peer.updates("a-1", |_| true);
    assert_eq!(times(&seen[0]).1, Some(START + LEVELS + REMUX));
    // At 600 s six tenths are done, so 400 s of it are left. That moves the time by less than five minutes, so the
    // client gets the fraction alone.
    h.host().set_now_ms((START + 600) * 1000);
    step.report(0.6);
    let line = peer.until(|line| line["type"] == json!("progress") || line["type"] == json!("job_update"));
    let (progress, key) = (&line["payload"], json!(KEY));
    assert_eq!((&progress["part"], &progress["fraction"]), (&json!("levels"), &json!(0.6)));
    assert_eq!((&progress["title"], progress.get("limit_s")), (&key, None));
    assert_eq!(times(&Peer::open(&h).shown("a-1")).1, Some(START + 600 + 400 + REMUX));
    // It ends sooner than its speed said.
    h.pace_news("a-1", 0, News::Done { work: work(PaceKind::Levels), ms: Some(600_000) });
    let seen = peer.updates("a-1", |_| true);
    assert_eq!(times(&seen[0]).1, Some(START + 600 + REMUX));
    drop(step);
}

/// A fraction counts without a client: the first one that comes sees what it made.
#[test]
fn a_fraction_counts_without_a_client() {
    let (step, remux) = held_step(None);
    let h = started(vec![("Remux", remux)], &[State::Remuxing]);
    h.wait("Remux", |h| called(h, "Remux"));
    h.pace_news("a-1", 0, News::Began(work(PaceKind::Remux)));
    // Once this speed is in the file, the owner has the time at which the remux began.
    h.pace_news("a-1", 0, News::Done { work: work(PaceKind::Checksums), ms: Some(7) });
    h.wait("the speed", |h| speeds(h).contains(&sample_of(PaceKind::Checksums, 7)));
    h.host().set_now_ms((START + 300) * 1000);
    for fraction in [0.75, f64::NAN, f64::INFINITY] {
        step.report(fraction);
    }
    // A quarter is left, which takes a third of the 300 s.
    assert_eq!(times(&Peer::open(&h).shown("a-1")).1, Some(START + 300 + 100));
    drop(step);
}

/// News of a step that does not run any more give their speed and nothing else.
#[test]
fn late_news_give_their_speed_alone() {
    let h = started(vec![("Remux", StepScript::Hang)], &[State::Remuxing]);
    h.wait("Remux", |h| called(h, "Remux"));
    h.pace_news("a-1", 9, News::Began(work(PaceKind::Levels)));
    h.pace_news("a-1", 9, News::Done { work: work(PaceKind::Remux), ms: Some(7) });
    h.pace_news("gone-1", 0, News::Done { work: work(PaceKind::Checksums), ms: Some(7) });
    h.wait("the speeds", |h| speeds(h).contains(&sample_of(PaceKind::Checksums, 7)));
    assert!(speeds(&h).contains(&sample_of(PaceKind::Remux, 7)));
    // The remux is still to come, at the middle of 7 ms and 1800 s, and no levels pass runs.
    let expected = Some(START + REMUX / 2);
    assert_eq!(times(&Peer::open(&h).shown("a-1")).1, expected);
}

fn sample_of(kind: PaceKind, ms: u64) -> Sample {
    Sample { kind, drive: None, disc: None, size: Some(4096), ms }
}

/// A harness whose job copies KEY from the disc in tok0, with the hold on that rip. The plan wants another title of
/// the same size too, which is copied already when `is_later`.
fn copying(is_later: bool) -> (Harness, String, Held) {
    let (step, rip) = held_step(None);
    let add_a_title = |record: &mut JobRecord| {
        let titles = &mut record.plan.as_mut().unwrap().titles;
        let mut planned = titles[0].clone();
        planned.key = "t01-00801".to_string();
        titles.push(planned);
        let mut title = record.titles[0].clone();
        (title.key, title.rip_index, title.verified) = ("t01-00801".to_string(), is_later.then_some(1), is_later);
        record.titles.push(title);
    };
    let (h, id) = started_with_disc(vec![("RipTitle", rip)], State::Ripping, add_a_title);
    h.wait("RipTitle", |h| called(h, "RipTitle"));
    (h, id, step)
}

impl Peer {
    /// Every progress until the answer to a request that is sent now.
    fn progress_so_far(&mut self) -> Vec<Value> {
        self.writer.write_all(b"{\"v\":1,\"type\":\"sessions\",\"id\":7}\n").unwrap();
        self.writer.flush().unwrap();
        let mut seen = Vec::new();
        loop {
            let mut line = self.until(|line| line["type"] == json!("progress") || line["id"] == json!(7));
            if line["id"] == json!(7) {
                return seen;
            }
            seen.push(line["payload"].take());
        }
    }
}

/// MakeMKV opens the disc anew for each title, for up to a minute and a half, and tells nothing that counts. A client
/// that is there and one that comes meanwhile hear how much of the disc is copied already.
#[test]
fn the_opening_for_a_later_title_tells_what_is_copied_already() {
    for kind in [PaceKind::Rip, PaceKind::RipExtra] {
        let (h, id, step) = copying(true);
        let mut peer = Peer::open(&h);
        peer.shown(&id);
        h.pace_news(&id, 0, News::Began(work(kind)));
        let copied = json!({"job": id, "step": "RipTitle", "title": KEY, "fraction": 0.0, "overall": 0.5});
        assert_eq!(peer.progress(|_| true), copied, "{kind:?}");
        // Each new client hears it, so the piece still has no fraction.
        for _ in 0..2 {
            let mut late = Peer::open(&h);
            late.shown(&id);
            assert_eq!(late.progress_so_far(), [copied.clone()], "{kind:?}");
        }
        // The client that was there does not hear it again. The first share of the copy goes out at once.
        step.report(0.2);
        let of_the_copy = json!({"job": id, "step": "RipTitle", "title": KEY, "fraction": 0.2, "overall": 0.6});
        assert_eq!(peer.progress_so_far(), [of_the_copy], "{kind:?}");
        // From now on MakeMKV says how far it is.
        let mut late = Peer::open(&h);
        late.shown(&id);
        assert_eq!(late.progress_so_far(), [] as [Value; 0], "{kind:?}");
        drop(step);
    }
}

/// Nothing is copied yet, and the app says that the copy has just started as long as it hears of no share.
#[test]
fn the_opening_for_the_first_title_tells_nothing() {
    let (h, id, step) = copying(false);
    let mut peer = Peer::open(&h);
    peer.shown(&id);
    h.pace_news(&id, 0, News::Began(work(PaceKind::Rip)));
    assert_eq!(peer.progress_so_far(), [] as [Value; 0]);
    let mut late = Peer::open(&h);
    late.shown(&id);
    assert_eq!(late.progress_so_far(), [] as [Value; 0]);
    drop(step);
}

/// What the engine says at the opening is no fraction of MakeMKV's: the time of the copy counts from its first share.
#[test]
fn what_is_copied_already_does_not_begin_the_count_of_the_time() {
    let (h, id, step) = copying(true);
    let mut peer = Peer::open(&h);
    peer.shown(&id);
    h.pace_news(&id, 0, News::Began(work(PaceKind::Rip)));
    peer.progress(|_| true);
    // The disc opens for 600 s, and half of the title is copied in the 600 s after that.
    h.host().set_now_ms((START + 600) * 1000);
    step.report(0.0);
    // The owner has counted it when it answers.
    assert_eq!(peer.progress_so_far().len(), 1);
    h.host().set_now_ms((START + 1200) * 1000);
    step.report(0.5);
    assert_eq!(times(&Peer::open(&h).shown(&id)).0, Some(START + 1800));
    drop(step);
}

/// The menu step says its limit, however short a time ago the last fraction went out, and its 0 stops no count.
#[test]
fn the_menu_step_says_its_limit_every_time() {
    let ((step, passes), (map, mapping)) = (held_step(None), held_step(None));
    let script = vec![
        ("Probe", ok(Event::ProbeDone)),
        ("ExtractSubtitleEvidence", passes),
        ("MakeMenuMap", mapping),
        ("Decide", StepScript::Hang),
    ];
    let h = started(script, &[State::Inspecting]);
    h.wait("the passes", |h| called(h, "ExtractSubtitleEvidence"));
    let mut peer = Peer::open(&h);
    // Until the snapshot is there the owner has no client to tell.
    peer.shown("a-1");
    step.report(1.0);
    peer.progress(|_| true);
    drop(step);
    for _ in 0..3 {
        map.report(0.0);
        let progress = peer.progress(|_| true);
        assert_eq!((&progress["step"], &progress["fraction"]), (&json!("MakeMenuMap"), &json!(0.0)));
        assert_eq!((&progress["limit_s"], progress.get("part")), (&json!(14_400), None));
    }
    // 840 s are a menu map's middle time. After 300 s of it the end is where it was.
    let map_work = Work { kind: PaceKind::MenuMap, title: None, size: None };
    h.pace_news("a-1", 0, News::Done { work: map_work.clone(), ms: Some(840_000) });
    h.pace_news("a-1", 0, News::Began(map_work));
    let end = Some(START + 840 + REMUX);
    assert_eq!(times(&peer.updates("a-1", |_| true)[0]).1, end);
    h.host().set_now_ms((START + 300) * 1000);
    map.report(0.0);
    assert_eq!(times(&Peer::open(&h).shown("a-1")).1, end);
    drop(map);
}

/// A cancelled step that goes on for a while: what it says of itself goes nowhere, but a piece of it that ended well
/// gives its speed. A forced shutdown cancels every step.
#[test]
fn a_cancelled_step_gives_its_speeds_and_no_progress() {
    for (request, payload) in [("cancel", json!({"job": "a-1"})), ("shutdown", json!({"force": true}))] {
        let (is_cancelled, step, remux) = deaf_step(Event::RemuxDone);
        let h = started(vec![("Remux", remux)], &[State::Remuxing]);
        h.wait("Remux", |h| called(h, "Remux"));
        let mut peer = Peer::open(&h);
        let line = json!({"v": 1, "type": request, "id": 1, "payload": payload});
        peer.writer.write_all(format!("{line}\n").as_bytes()).unwrap();
        peer.writer.flush().unwrap();
        is_cancelled.recv_timeout(longest()).unwrap();
        step.report(0.5);
        h.pace_news("a-1", 0, News::Done { work: work(PaceKind::Remux), ms: Some(9) });
        drop(step);
        let line = peer.until(|line| line["type"] == json!("progress") || line["id"] == json!(1));
        assert_eq!(line["type"], json!("ok"), "{request}: {line}");
        assert!(speeds(&h).contains(&sample_of(PaceKind::Remux, 9)), "{request}");
    }
}

/// The number of places in the file phase moves the times of the jobs in line. No job goes on here when it changes,
/// since both jobs with a place keep it.
#[test]
fn another_number_of_places_moves_the_times() {
    let h = started(vec![("Remux", StepScript::Hang), ("Remux", StepScript::Hang)], &[
        State::Remuxing,
        State::Remuxing,
        EJECTED,
    ]);
    h.wait("both remuxes", |h| h.steps().calls().iter().filter(|call| *call == "Remux").count() == 2);
    let mut peer = Peer::open(&h);
    // Until the snapshot is there the owner has no client to tell.
    peer.shown("c-1");
    let mut library = || times(&peer.updates("c-1", |_| true)[0]).1;
    // The second job has a pass before its remux, so the first one leaves its place sooner.
    h.pace_news("b-1", 0, News::Began(work(PaceKind::Levels)));
    let (first, second) = (START + REMUX, START + LEVELS + REMUX);
    assert_eq!(library(), Some(second + REMUX));
    for (places, begins) in [(2, first), (1, second)] {
        assert_eq!(request(&h, "settings_set", json!({"file_phase_concurrency": places}))["type"], json!("ok"));
        assert_eq!(library(), Some(begins + REMUX), "{places}");
    }
}

/// A job that failed and is answered with a retry stands in the line with the state it goes on in.
#[test]
fn a_retried_job_that_waits_for_its_place_has_its_time() {
    let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Inspecting) };
    let h = started(vec![("Remux", StepScript::Hang)], &[State::Remuxing, failed]);
    h.wait("Remux", |h| called(h, "Remux"));
    let mut peer = Peer::open(&h);
    assert_eq!(times(&peer.shown("b-1")).0, None);
    assert_eq!(request(&h, "retry", json!({"job": "b-1"}))["type"], json!("ok"));
    let seen = peer.updates("b-1", |_| true);
    assert_eq!(times(&seen[0]).1, Some(START + 2 * REMUX));
}

/// What an earlier client was told says nothing about what the one that is there now was shown.
#[test]
fn a_new_client_is_told_from_what_it_was_shown() {
    let (step, remux) = held_step(None);
    let h = started(vec![("Remux", remux)], &[State::Remuxing]);
    h.wait("Remux", |h| called(h, "Remux"));
    assert_eq!(times(&Peer::open(&h).shown("a-1")).1, Some(START + REMUX));
    h.pace_news("a-1", 0, News::Began(work(PaceKind::Levels)));
    let mut peer = Peer::open(&h);
    assert_eq!(times(&peer.shown("a-1")).1, Some(START + LEVELS + REMUX));
    h.pace_news("a-1", 0, News::Done { work: work(PaceKind::Levels), ms: None });
    assert_eq!(times(&peer.updates("a-1", |_| true)[0]).1, Some(START + REMUX));
    drop(step);
}

/// A finished job has no times, in the snapshot and in the history.
#[test]
fn a_finished_job_has_no_expected_times() {
    let h = started(Vec::new(), &[State::Filed]);
    let history = request(&h, "history", json!({"before": null}));
    let shown = Peer::open(&h).shown("a-1");
    for summary in [&history["payload"]["result"][0], &shown] {
        assert_eq!(summary["id"], json!("a-1"), "{history}");
        let keys = ["expected_disc_out_unix", "expected_in_library_unix", "expected"];
        assert!(keys.iter().all(|key| summary.get(key).is_none()), "{summary}");
    }
}

/// Speeds that cannot be read or written cost a line of engine.log each, and no job.
#[test]
fn a_pace_json_that_is_no_file_costs_two_lines() {
    let h = started(vec![("Remux", StepScript::Hang)], &[State::Remuxing]);
    h.stop();
    let path = h.data().join("pace.json");
    fs::remove_file(&path).unwrap();
    fs::create_dir_all(path.join("made-up")).unwrap();
    h.restart();
    assert_eq!(times(&Peer::open(&h).shown("a-1")), (None, None, "No estimate yet."));
    h.pace_news("a-1", 0, News::Done { work: work(PaceKind::Remux), ms: Some(9) });
    let count = |h: &Harness, words: &str| h.engine_log().lines().filter(|line| line.contains(words)).count();
    h.wait("the second line", |h| count(h, "pace.json could not be written: ") == 1);
    assert_eq!(count(&h, "pace.json is dropped, so the expected times begin anew: "), 1);
    // The engine keeps the speed in memory all the same.
    assert_eq!(times(&Peer::open(&h).shown("a-1")).1, Some(START));
}
