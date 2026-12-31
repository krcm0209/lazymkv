//! Where the disc of a job is, as the clients are told it (the desktop app's status page, SP-E80): a job's `disc` and a
//! drive's `in_line`, over scripted steps.

use super::*;
use serde_json::Value;

/// The `disc` of a job's summary, None where it has none.
fn place(summary: &Value) -> Option<&str> {
    summary.get("disc").map(|place| place.as_str().expect("a place"))
}

/// The place and the drive of each of `summaries`.
fn places(summaries: &[Value]) -> Vec<(Option<&str>, &str)> {
    summaries.iter().map(|summary| (place(summary), summary["drive"].as_str().expect("a drive"))).collect()
}

/// The drives of an overview or a snapshot whose disc waits in line.
fn in_line(overview: &Value) -> Vec<&str> {
    let drives = overview["drives"].as_array().expect("the overview has drives").iter();
    let waits = drives.filter(|drive| drive.get("in_line") == Some(&json!(true)));
    waits.filter_map(|drive| drive["drive"].as_str()).collect()
}

/// What a client that connects now is shown of the job `id`.
fn shown(h: &Harness, id: &str) -> Value {
    Peer::open(h).shown(id)
}

/// The drive `drive` holds `disc`, which waits in the token's queue.
fn is_queued(h: &Harness, drive: &str, disc: &str) -> bool {
    h.drives_json()["drives"][drive] == json!({"fingerprint": h.fingerprint(disc), "handled": false})
}

fn is_out(h: &Harness, drive: &str) -> bool {
    h.drives_json()["drives"][drive]["fingerprint"].is_null()
}

fn hang(step: &'static str) -> (&'static str, StepScript) {
    (step, StepScript::Hang)
}

/// The disc `disc-a` in tok0, whose job waits for the internet before it plans.
fn waits_for_the_internet() -> (Harness, String) {
    let script = vec![("RunScan", ok(Event::ScanDone)), ("Plan", ok(Event::NetworkNeeded)), hang("Plan")];
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("AwaitingNetwork", |h| h.state_of(&id) == "AwaitingNetwork");
    (h, id)
}

/// The disc `disc-a` in tok0, whose scan failed with `class`.
fn failed_scan(class: FailureClass, then: Vec<(&'static str, StepScript)>) -> (Harness, String) {
    let fails = ("RunScan", ok(Event::ScanFailed { failure: failure(class) }));
    let h = Harness::new_scripted([fails].into_iter().chain(then).collect(), json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    (h, id)
}

/// Nothing happens to such a job when its disc goes, so only this says it.
#[test]
fn a_disc_that_is_pulled_from_a_waiting_job_is_told() {
    let (h, id) = waits_for_the_internet();
    let mut peer = Peer::open(&h);
    assert_eq!(place(&peer.shown(&id)), Some("in"));
    let lines = h.transitions(&id).len();
    h.remove("tok0");
    h.deliver();
    let told = peer.updates(&id, |_| true).remove(0);
    assert_eq!((place(&told), &told["state"]["state"]), (None, &json!("AwaitingNetwork")));
    assert_eq!(place(&shown(&h, &id)), None);
    assert_eq!(h.transitions(&id).len(), lines);
}

/// The same `job_update` takes the place away and has the sentence that asks for the disc (SP-E87).
#[test]
fn a_disc_that_is_pulled_from_a_failed_job_is_told() {
    let (h, id) = failed_scan(FailureClass::Unknown, vec![]);
    let mut peer = Peer::open(&h);
    let failed = "Something went wrong, and this disc is not filed.";
    let before = peer.shown(&id);
    assert_eq!((place(&before), &before["plain"]["said"]), (Some("in"), &json!(failed)));
    let in_history = |h: &Harness| request(h, "history", json!({"before": null}))["payload"]["result"][0].take();
    assert_eq!(place(&in_history(&h)), Some("in"));
    h.remove("tok0");
    h.deliver();
    let told = peer.updates(&id, |_| true).remove(0);
    let asks = format!("{failed} Before you try again, put the disc in the drive.");
    assert_eq!((place(&told), &told["plain"]["said"]), (None, &json!(asks)));
    assert_eq!(place(&in_history(&h)), None);
}

/// It is put into another drive, and the job goes on there.
#[test]
fn a_disc_that_comes_back_to_a_waiting_job_is_told() {
    let (h, id) = waits_for_the_internet();
    h.remove("tok0");
    h.wait("an empty drive", |h| is_out(h, "tok0"));
    let mut peer = Peer::open(&h);
    assert_eq!(place(&peer.shown(&id)), None);
    let lines = h.transitions(&id).len();
    h.insert("tok1", "disc-a");
    h.deliver();
    assert_eq!(places(&peer.updates(&id, |_| true)), [(Some("in"), "tok1")]);
    assert_eq!(h.transitions(&id).len(), lines);
}

/// The engine works on one disc at a time. One without a job is told of by its drive alone.
#[test]
fn a_disc_behind_another_is_in_line_until_its_turn() {
    let h = Harness::new_scripted(vec![hang("RunScan"), hang("RunScan")], json!({}));
    h.insert("tok0", "disc-a");
    h.wait("the first scan", |h| h.steps().calls() == ["RunScan"]);
    let mut peer = Peer::open(&h);
    h.insert("tok1", "disc-b");
    h.deliver();
    let waits = peer.overview(|overview| !in_line(overview).is_empty());
    assert_eq!(in_line(&waits), ["tok1"]);
    assert_eq!(drives_in(&waits), ["tok0 disc DISC-A", "tok1 disc DISC-B"]);
    assert_eq!(in_line(&Peer::open(&h).overview(|_| true)), ["tok1"]);
    // Its turn comes. The job is told at once, and the drive up to a second later.
    let second = id_of(&h, "disc-b");
    h.remove("tok0");
    h.deliver();
    assert_eq!(places(&peer.updates(&second, |_| true)), [(Some("in"), "tok1")]);
    let begins = peer.overview(|overview| in_line(overview).is_empty());
    assert_eq!(drives_in(&begins), ["tok1 disc DISC-B"]);
}

/// A job whose disc went and came back while another one is in work: nobody has to put it in again. Its `drive` is the
/// one that the disc is in now, although the job knows that drive only when its turn comes.
#[test]
fn a_disc_that_comes_back_behind_another_is_in_line_for_its_job() {
    let mut script = disc_phase();
    script[3] = hang("RipTitle");
    script.extend([hang("RunScan"), hang("RipTitle")]);
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("the rip", |h| h.steps().calls().last().map(String::as_str) == Some("RipTitle"));
    h.insert("tok1", "disc-b");
    h.wait("the other disc", |h| is_queued(h, "tok1", "disc-b"));
    let mut peer = Peer::open(&h);
    assert_eq!(place(&peer.shown(&id)), Some("in"));
    h.remove("tok0");
    h.wait("the job of the other disc", |h| h.job_ids().len() == 2);
    // It comes back in another drive, leaves the line, and comes back once more.
    h.insert("tok2", "disc-a");
    h.wait("the disc in line", |h| is_queued(h, "tok2", "disc-a"));
    assert_eq!(places(&[shown(&h, &id)]), [(Some("in_line"), "tok2")]);
    assert_eq!(h.record(&id).drive, "tok0");
    h.remove("tok2");
    h.wait("an empty drive", |h| is_out(h, "tok2"));
    h.insert("tok0", "disc-a");
    h.wait("the disc in line again", |h| is_queued(h, "tok0", "disc-a"));
    h.remove("tok1");
    h.deliver();
    let told = peer.updates(&id, |summary| place(summary) == Some("in"));
    let mut told = places(&told);
    told.dedup();
    let expected =
        [(None, "tok0"), (Some("in_line"), "tok2"), (None, "tok0"), (Some("in_line"), "tok0"), (Some("in"), "tok0")];
    assert_eq!(told, expected);
}

/// A drive could not read the disc, and the user has cleaned it and put it in again. Its turn starts that job again.
#[test]
fn a_failed_disc_that_comes_back_behind_another_is_in_line() {
    let (h, id) = failed_scan(FailureClass::MediaReadError, vec![hang("RunScan"), hang("RunScan")]);
    h.remove("tok0");
    h.insert("tok1", "disc-b");
    h.wait("the other disc's scan", |h| h.steps().calls() == ["RunScan", "RunScan"]);
    let mut peer = Peer::open(&h);
    assert_eq!(place(&peer.shown(&id)), None);
    h.insert("tok0", "disc-a");
    h.deliver();
    let told = peer.updates(&id, |_| true);
    assert_eq!((places(&told), &told[0]["state"]["state"]), (vec![(Some("in_line"), "tok0")], &json!("Failed")));
    assert_eq!(told[0]["expected"], json!("No time while it waits for the disc in the drive."));
    h.remove("tok1");
    h.deliver();
    let told = peer.updates(&id, |_| true);
    assert_eq!((places(&told), &told[0]["state"]["state"]), (vec![(Some("in"), "tok0")], &json!("Fingerprinted")));
}

/// A copy that failed for another reason does not go on with its disc: that gets a new job. So the old one asks for it
/// as before, and only the drive says that the disc waits.
#[test]
fn a_disc_in_line_for_a_new_job_is_not_the_old_ones() {
    let (h, id) = failed_scan(FailureClass::Unknown, vec![hang("RunScan"), hang("RunScan")]);
    h.remove("tok0");
    h.insert("tok1", "disc-b");
    h.wait("the other disc's scan", |h| h.steps().calls() == ["RunScan", "RunScan"]);
    h.insert("tok0", "disc-a");
    h.wait("the disc in line", |h| is_queued(h, "tok0", "disc-a"));
    assert_eq!(place(&shown(&h, &id)), None);
    assert_eq!(in_line(&Peer::open(&h).overview(|_| true)), ["tok0"]);
}

/// The drive says that it is empty when it has opened. The job says so as soon as its step is done, or then.
#[test]
fn an_ejected_disc_is_in_no_drive() {
    // The step ends before the drive says so.
    let mut script = disc_phase();
    script.push(hang("Probe"));
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("the work on the copy", |h| h.state_of(&id) == "Inspecting");
    let mut peer = Peer::open(&h);
    assert_eq!(place(&peer.shown(&id)), Some("in"));
    h.remove("tok0");
    h.deliver();
    let told = peer.updates(&id, |_| true).remove(0);
    assert_eq!((place(&told), &told["state"]["state"]), (None, &json!("Inspecting")));

    // A disc that could not be read comes out. Its job says so with its failure.
    let mut script = disc_phase();
    script[3] = ("RipTitle", ok(Event::TitleUnreadable));
    script[4] = ("RipTitle", ok(Event::DiscUnfinished));
    let h = Harness::new_scripted(script, json!({}));
    let id = id_of(&h, "disc-a");
    let mut peer = Peer::open(&h);
    peer.overview(|_| true);
    h.insert("tok0", "disc-a");
    h.deliver();
    let told = peer.updates(&id, |summary| summary["state"]["state"] == json!("Failed"));
    let (last, before) = told.split_last().expect("the failure");
    assert!(before.iter().all(|summary| place(summary) == Some("in")), "{before:?}");
    assert_eq!(place(last), None);
}

/// The drive can open before the step that opens it is done. Nobody has to put that disc in again.
#[test]
fn a_disc_that_comes_out_by_itself_is_never_missing() {
    let (done, ends) = channel::<()>();
    let eject = move |_: &CancelToken, _: &(dyn Fn(Option<&str>, f64) + Sync)| {
        let _ = ends.recv_timeout(Duration::from_secs(20) * ci_factor());
        StepResult { event: Some(Event::Ejected), message: None }
    };
    let mut script = disc_phase();
    script[5] = ("Eject", StepScript::Does(Box::new(eject)));
    script.push(hang("Probe"));
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("the eject", |h| h.steps().calls().last().map(String::as_str) == Some("Eject"));
    let mut peer = Peer::open(&h);
    assert_eq!(place(&peer.shown(&id)), Some("in"));
    h.remove("tok0");
    h.wait("an empty drive", |h| is_out(h, "tok0"));
    assert_eq!(place(&shown(&h, &id)), Some("in"));
    drop(done);
    let told = peer.updates(&id, |_| true).remove(0);
    assert_eq!((place(&told), &told["state"]["state"]), (None, &json!("Ejected")));
}

/// Two jobs of one drive are not over, and one disc is in it. Every client learned it only by guessing.
#[test]
fn after_an_engine_start_the_snapshot_says_whose_disc_it_is() {
    let h = Harness::new_scripted(vec![hang("RunScan"), hang("RunScan"), hang("RunScan")], json!({}));
    let ids = ["disc-a", "disc-b"].map(|disc| id_of(&h, disc));
    h.insert("tok0", "disc-a");
    h.wait("the first scan", |h| h.steps().calls().len() == 1);
    h.remove("tok0");
    h.insert("tok0", "disc-b");
    h.wait("the second scan", |h| h.steps().calls().len() == 2);
    h.restart();
    let jobs = Peer::open(&h).until(|line| line["type"] == json!("snapshot"))["payload"]["jobs"].take();
    let job = |id: &String| jobs.as_array().unwrap().iter().find(|job| job["id"] == json!(id)).unwrap();
    assert_eq!(ids.each_ref().map(|id| place(job(id))), [None, Some("in")]);

    // A failed copy has its disc back too, so "Try again" works.
    let (h, id) = failed_scan(FailureClass::Unknown, vec![]);
    h.restart();
    assert_eq!(place(&shown(&h, &id)), Some("in"));
}

/// The copy is done, and the disc went into the other drive while no engine ran. The engine gives such a disc out, but
/// this drive does not let it go. The record keeps the drive that the disc was copied in, and the summary has the one
/// that it is in.
#[test]
fn after_an_engine_start_a_copied_disc_is_in_the_drive_that_holds_it() {
    let mut script = disc_phase();
    script.extend([hang("Probe"), hang("Probe")]);
    let h = Harness::new_scripted(script, json!({}));
    h.insert("tok0", "disc-a");
    let id = id_of(&h, "disc-a");
    h.wait("the work on the copy", |h| h.state_of(&id) == "Inspecting");
    assert_eq!(places(&[shown(&h, &id)]), [(Some("in"), "tok0")]);
    h.remove("tok0");
    h.insert("tok1", "disc-a");
    h.ejector().fail_next("stuck");
    h.restart();
    h.wait("the eject", |h| h.ejector().calls() == ["tok1"]);
    let mut peer = Peer::open(&h);
    assert_eq!(places(&[peer.shown(&id)]), [(Some("in"), "tok1")]);
    assert_eq!(h.state_of(&id), "Inspecting");
    assert_eq!(h.record(&id).drive, "tok0");
    // Once it is in no drive, only the record's is left to name.
    h.remove("tok1");
    h.deliver();
    assert_eq!(places(&peer.updates(&id, |_| true)), [(None, "tok0")]);
}

/// The drive could not read a disc without a name, and the user has put it into another drive, where it waits in line.
/// The message calls it by the drive that stands beside it in the summary, not by the one in the record.
#[test]
fn a_disc_that_is_called_by_its_drive_is_called_by_the_one_it_is_in() {
    let unreadable = ok(Event::ScanFailed { failure: failure(FailureClass::MediaReadError) });
    let h = Harness::new_scripted(vec![("RunScan", unreadable), hang("RunScan")], json!({}));
    h.insert("tok0", "disc-1");
    let id = id_of(&h, "disc-1");
    h.wait("Failed", |h| h.state_of(&id) == "Failed");
    let named = |h: &Harness| {
        let summary = shown(h, &id);
        let sentence = summary["sentence"].as_str().expect("a sentence");
        let about = summary["plain"]["about"].as_str().expect("what it is about");
        assert!(sentence.starts_with(&format!("{about}: ")), "{sentence}");
        [summary["drive"].as_str().expect("a drive").to_string(), about.to_string()]
    };
    assert_eq!(named(&h), ["tok0", "The disc in drive tok0"]);
    h.remove("tok0");
    h.insert("tok1", "disc-b");
    h.wait("the other disc's scan", |h| h.steps().calls() == ["RunScan", "RunScan"]);
    // While it is in no drive, only the record's is left to name.
    assert_eq!(named(&h), ["tok0", "The disc in drive tok0"]);
    h.insert("tok2", "disc-1");
    h.wait("the disc in line", |h| is_queued(h, "tok2", "disc-1"));
    assert_eq!(h.record(&id).drive, "tok0");
    assert_eq!(named(&h), ["tok2", "The disc in drive tok2"]);
}

/// Every update of a job that `peer` got before the engine answers what it asks now.
fn updates_until_now(peer: &mut Peer) -> Vec<Value> {
    let line = json!({"v": 1, "type": "history", "id": 7, "payload": {"before": null}});
    peer.writer.write_all(format!("{line}\n").as_bytes()).unwrap();
    peer.writer.flush().unwrap();
    let mut updates = Vec::new();
    loop {
        let line = peer.until(|line| line["type"] == json!("job_update") || line["id"] == json!(7));
        if line["id"] == json!(7) {
            return updates;
        }
        updates.push(line);
    }
}

#[test]
fn nothing_more_is_sent_while_nothing_changes() {
    let (h, id) = waits_for_the_internet();
    // The first message that this engine gets is that of a client. Its snapshot has the place already.
    h.restart();
    let mut peer = Peer::open(&h);
    assert_eq!(place(&peer.shown(&id)), Some("in"));
    assert_eq!(updates_until_now(&mut peer), [] as [Value; 0]);
    // Another client, a changed setting, and a second look at the disc.
    let settings = json!({"minlength_s": 201});
    assert_eq!(request(&h, "settings_set", settings)["type"], json!("ok"));
    h.settle();
    assert_eq!(updates_until_now(&mut peer), [] as [Value; 0]);
    // A change is told once.
    h.remove("tok0");
    h.settle();
    let told = updates_until_now(&mut peer);
    assert_eq!(told.iter().map(|line| place(&line["payload"])).collect::<Vec<_>>(), [None]);
}
