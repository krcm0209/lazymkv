//! What one line of the engine's pipe means to the app (design part 7.3; Rulings SP-R7, SP-R16). The version comes
//! first: an engine of another version may send what this app cannot read, or what it would read wrongly.

use std::collections::BTreeMap;

use lazymkv_core::ipc::{engine_version, read_reply, Envelope, JobUpdate, Notification, Overview, Progress, Reply,
    SelfTest, Snapshot, StopReason, Stopping, PROTOCOL_VERSION};
use serde_json::{from_value, Value};

/// The jobs' states in which the engine works on them, by their names on the pipe: `State`'s disc and file phases. An
/// engine of another version may write more or less beside the name, so nothing but the name is read.
const IN_WORK: [&str; 13] = ["Detected", "Fingerprinted", "Scanned", "Planned", "Ripping", "Copying", "RipVerified",
    "Ejected", "Extracting", "Inspecting", "Decided", "Remuxing", "Verified"];

/// What a line of the engine says.
#[derive(Clone, Debug, PartialEq)]
pub enum Incoming {
    /// The engine has another version than this app, or speaks another protocol, or does not name its version. Nothing
    /// else of such a line is read.
    OtherVersion {
        /// The engine's version; None when the line does not name it.
        version: Option<String>,
        /// The engine speaks this app's protocol.
        same_protocol: bool,
        /// The line lists a job that is in work. Only a snapshot lists jobs.
        working: bool,
    },
    /// Everything the engine has, and the times of each of its jobs, by the job's ID.
    Snapshot(Box<Snapshot>, BTreeMap<String, Times>),
    /// All of that but the jobs.
    Overview(Box<Overview>),
    /// A job changed.
    Job(Box<JobUpdate>, Times),
    /// How far a step is.
    Progress(Progress),
    /// A check ended.
    SelfTest(SelfTest),
    /// A message for the user.
    Notice(Box<Notification>),
    /// The engine stops on purpose.
    Stopping(StopReason),
    /// The answer to a request of this app.
    Answer {
        /// The request's number.
        id: u64,
        /// What the engine gave back, or why it refused.
        result: Result<Value, String>,
    },
    /// Nothing for the app: a kind of message it does not use, or a line it cannot read.
    Unknown,
}

/// When a job's disc comes out and when the job is in the library, as the engine expects it, in Unix seconds. Each is
/// None while the engine has no estimate, and from an engine that makes none.
///
/// `core`'s types do not have the two yet, so they are read beside them (SP-R16). Whoever adds them there takes this
/// out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    /// `expected_disc_out_unix`.
    pub disc_out: Option<u64>,
    /// `expected_in_library_unix`.
    pub in_library: Option<u64>,
}

/// Reads one line of the engine, for an app of the version `own_version`.
pub fn incoming(line: &str, own_version: &str) -> Incoming {
    match read_reply(line) {
        Ok(Reply::Ok { id: Some(id), result }) => Incoming::Answer { id, result: Ok(result) },
        Ok(Reply::Error { id: Some(id), message, .. }) => Incoming::Answer { id, result: Err(message) },
        Ok(Reply::Push(envelope)) => pushed(envelope, own_version),
        // An answer to nobody's request.
        Ok(_) => Incoming::Unknown,
        Err(_) => foreign(line),
    }
}

/// A message of an engine that speaks this app's protocol. Its payload is still raw JSON.
fn pushed(Envelope { kind, payload, .. }: Envelope, own_version: &str) -> Incoming {
    if matches!(kind.as_str(), "snapshot" | "overview") && engine_version(&payload) != Some(own_version) {
        return other_version(&payload, true);
    }
    let read = match kind.as_str() {
        "snapshot" => {
            let times = times_of_jobs(&payload);
            from_value(payload).map(|snapshot| Incoming::Snapshot(snapshot, times))
        }
        "overview" => from_value(payload).map(Incoming::Overview),
        "job_update" => {
            let times = times(&payload);
            from_value(payload).map(|update| Incoming::Job(update, times))
        }
        "progress" => from_value(payload).map(Incoming::Progress),
        "selftest_result" => from_value(payload).map(Incoming::SelfTest),
        "notice" => from_value(payload).map(Incoming::Notice),
        "stopping" => from_value(payload).map(|Stopping { reason }| Incoming::Stopping(reason)),
        _ => Ok(Incoming::Unknown),
    };
    // serde's text goes nowhere, since it can quote a title.
    read.unwrap_or(Incoming::Unknown)
}

/// A line that is no message of this app's protocol: one of another protocol, or none at all. An answer is still read,
/// by the names that ours has: only it tells the app that such an engine does not take the request to restart.
fn foreign(line: &str) -> Incoming {
    let Ok(message) = serde_json::from_str::<Value>(line) else { return Incoming::Unknown };
    match message.get("v").and_then(Value::as_u64) {
        Some(protocol) if protocol != u64::from(PROTOCOL_VERSION) => {}
        _ => return Incoming::Unknown,
    }
    let payload = message.get("payload").unwrap_or(&Value::Null);
    let of_answer = |key: &str| payload.get(key).cloned().unwrap_or(Value::Null);
    match (message.get("type").and_then(Value::as_str), message.get("id").and_then(Value::as_u64)) {
        (Some("ok"), Some(id)) => Incoming::Answer { id, result: Ok(of_answer("result")) },
        (Some("error"), Some(id)) => {
            let message = of_answer("message").as_str().unwrap_or_default().to_string();
            Incoming::Answer { id, result: Err(message) }
        }
        _ => other_version(payload, false),
    }
}

fn other_version(payload: &Value, same_protocol: bool) -> Incoming {
    let version = engine_version(payload).map(str::to_string);
    Incoming::OtherVersion { version, same_protocol, working: jobs(payload).any(in_work) }
}

/// The objects of a snapshot's jobs; none for every other payload.
fn jobs(payload: &Value) -> impl Iterator<Item = &Value> {
    payload.get("jobs").and_then(Value::as_array).into_iter().flatten()
}

/// A job's state is an object with the state's name in it, `{"state": {"state": "Ripping"}}`.
fn in_work(job: &Value) -> bool {
    let name = job.get("state").and_then(|state| state.get("state")).and_then(Value::as_str);
    name.is_some_and(|name| IN_WORK.contains(&name))
}

fn times_of_jobs(payload: &Value) -> BTreeMap<String, Times> {
    jobs(payload).filter_map(|job| Some((job.get("id")?.as_str()?.to_string(), times(job)))).collect()
}

fn times(job: &Value) -> Times {
    let unix = |key: &str| job.get(key).and_then(Value::as_u64);
    Times { disc_out: unix("expected_disc_out_unix"), in_library: unix("expected_in_library_unix") }
}

#[cfg(test)]
mod tests {
    use lazymkv_core::check_text::CheckCode;
    use lazymkv_core::ipc::{push_line, reply_error, reply_ok, EngineInfo, JobSummary, OutputStream, Push,
        SelfTestCheck};
    use lazymkv_core::job::{FailureClass, Held, NotifyEvent, State};
    use lazymkv_core::plan::Mode;
    use lazymkv_core::settings::Settings;
    use serde_json::json;

    use super::*;

    const OWN: &str = "0.2.0";

    fn overview(version: &str) -> Overview {
        Overview {
            settings: Settings::default(),
            problems: Vec::new(),
            secrets: BTreeMap::new(),
            selftest: SelfTest::default(),
            keep_open: Vec::new(),
            discs_waiting: Vec::new(),
            engine: EngineInfo { version: version.into(), started_unix: 7 },
            drives: Vec::new(),
        }
    }

    fn job(id: &str, state: State) -> JobSummary {
        JobSummary {
            id: id.into(),
            state,
            title: Some("The Paper Lighthouse".into()),
            episodes: None,
            fingerprint: "f".into(),
            drive: "E:".into(),
            created_unix: 1,
            updated_unix: 2,
            review_reasons: Vec::new(),
            notes: Vec::new(),
            class: None,
            message: None,
            struggling: false,
            filed_unix: None,
            sentence: None,
            expected_disc_out_unix: None,
            expected_in_library_unix: None,
            expected: None,
        }
    }

    fn snapshot(version: &str, jobs: Vec<JobSummary>) -> Snapshot {
        Snapshot { jobs, overview: overview(version) }
    }

    fn line(push: Push) -> String {
        push_line(&push, None)
    }

    /// `line` with `change` made to its JSON.
    fn changed(line: &str, change: impl FnOnce(&mut Value)) -> String {
        let mut message: Value = serde_json::from_str(line).unwrap();
        change(&mut message);
        message.to_string()
    }

    fn other(version: Option<&str>, same_protocol: bool, working: bool) -> Incoming {
        Incoming::OtherVersion { version: version.map(str::to_string), same_protocol, working }
    }

    #[test]
    fn the_version_is_read_before_the_rest() {
        let unreadable = |version: &str| {
            let readable = line(Push::Snapshot(snapshot(version, Vec::new())));
            changed(&readable, |message| message["payload"]["jobs"] = json!(3))
        };
        assert_eq!(incoming(&unreadable("9.9.9"), OWN), other(Some("9.9.9"), true, false));
        assert_eq!(incoming(&unreadable(OWN), OWN), Incoming::Unknown);
        // One that this app could read is not taken for its own engine's either.
        let line = line(Push::Overview(overview("0.1.0")));
        assert_eq!(incoming(&line, OWN), other(Some("0.1.0"), true, false));
    }

    #[test]
    fn another_protocol_is_another_version() {
        let ours = line(Push::Snapshot(snapshot(OWN, vec![job("a", State::Ripping)])));
        let theirs = changed(&ours, |message| message["v"] = json!(2));
        assert_eq!(incoming(&theirs, OWN), other(Some(OWN), false, true));
        assert_eq!(incoming(r#"{"v":2,"type":"greeting","payload":"hello"}"#, OWN), other(None, false, false));
        // An envelope that is not ours beside the number.
        assert_eq!(incoming(r#"{"v":3,"kind":"greeting"}"#, OWN), other(None, false, false));
    }

    /// `AskRestart` needs the refusal of an engine that takes no request of this version (SP-R6).
    #[test]
    fn an_answer_is_read_in_every_protocol() {
        let foreign = |line: String| changed(&line, |message| message["v"] = json!(2));
        let refused = reply_error(Some(4), "protocol version 1 is not supported", &[]);
        let expected = |result| Incoming::Answer { id: 4, result };
        for line in [refused.clone(), foreign(refused)] {
            assert_eq!(incoming(&line, OWN), expected(Err("protocol version 1 is not supported".into())));
        }
        let taken = reply_ok(Some(4), json!({"bytes": 5}));
        for line in [taken.clone(), foreign(taken)] {
            assert_eq!(incoming(&line, OWN), expected(Ok(json!({"bytes": 5}))));
        }
        // A refusal without words is one all the same.
        assert_eq!(incoming(r#"{"v":2,"type":"error","id":4}"#, OWN), expected(Err(String::new())));
        // An answer to nobody's request.
        assert_eq!(incoming(&reply_error(None, "the line is not a JSON message", &[]), OWN), Incoming::Unknown);
    }

    #[test]
    fn an_engine_without_a_version_is_another_one() {
        let silent = changed(&line(Push::Snapshot(snapshot(OWN, vec![job("a", State::Scanned)]))), |message| {
            message["payload"].as_object_mut().unwrap().remove("engine");
        });
        assert_eq!(incoming(&silent, OWN), other(None, true, true));
        let empty = line(Push::Snapshot(snapshot("", Vec::new())));
        assert_eq!(incoming(&empty, OWN), other(Some(""), true, false));
    }

    #[test]
    fn an_unknown_message_is_passed_over() {
        let output = Push::CommandOutput { stream: OutputStream::Stdout, line: "a line".into() };
        for line in [
            push_line(&output, Some(3)),
            r#"{"v":1,"type":"something_new","id":null,"payload":{"a":1}}"#.to_string(),
            r#"{"v":1,"type":"job_update","id":null,"payload":{"id":"a"}}"#.to_string(),
            r#"{"v":1,"type":"stopping","id":null}"#.to_string(),
            r#"{"type":"snapshot"}"#.to_string(),
            r#"{"v":1"#.to_string(),
            "[]".to_string(),
            "7".to_string(),
            String::new(),
        ] {
            assert_eq!(incoming(&line, OWN), Incoming::Unknown, "{line}");
        }
    }

    #[test]
    fn the_two_times_are_read_when_they_are_there() {
        let jobs = vec![job("a", State::Ripping), job("b", State::Filed)];
        let both = Times { disc_out: Some(100), in_library: Some(200) };
        let with_times = |job: &mut Value| {
            job["expected_disc_out_unix"] = json!(100);
            job["expected_in_library_unix"] = json!(200);
        };
        let expects = |disc_out, in_library| JobSummary {
            expected_disc_out_unix: disc_out,
            expected_in_library_unix: in_library,
            ..jobs[0].clone()
        };
        let bare = line(Push::Snapshot(snapshot(OWN, jobs.clone())));
        let told = changed(&bare, |message| with_times(&mut message["payload"]["jobs"][0]));
        let times = BTreeMap::from([("a".to_string(), both), ("b".to_string(), Times::default())]);
        let read = snapshot(OWN, vec![expects(Some(100), Some(200)), jobs[1].clone()]);
        assert_eq!(incoming(&told, OWN), Incoming::Snapshot(Box::new(read), times));

        let update = JobUpdate { summary: jobs[0].clone(), plan: None, collisions: None };
        let bare = line(Push::JobUpdate(update.clone()));
        assert_eq!(incoming(&bare, OWN), Incoming::Job(Box::new(update.clone()), Times::default()));
        let told = changed(&bare, |message| with_times(&mut message["payload"]));
        let read = |summary| Box::new(JobUpdate { summary, ..update.clone() });
        assert_eq!(incoming(&told, OWN), Incoming::Job(read(expects(Some(100), Some(200))), both));
        // Without an estimate the engine may write `null`.
        let one = changed(&told, |message| message["payload"]["expected_disc_out_unix"] = Value::Null);
        let library = Times { disc_out: None, in_library: Some(200) };
        assert_eq!(incoming(&one, OWN), Incoming::Job(read(expects(None, Some(200))), library));
    }

    #[test]
    fn every_other_message_of_our_engine_is_read() {
        let progress = Progress {
            job: "a".into(),
            step: "RipTitle".into(),
            title: None,
            fraction: 0.5,
            overall: Some(0.25),
            part: None,
            limit_s: None,
        };
        let check = SelfTestCheck {
            name: "makemkv".into(),
            ok: true,
            detail: "found".into(),
            path: None,
            version: None,
            found: None,
            busy: false,
            code: CheckCode::Other,
            host: None,
            minimum: None,
            free_bytes: None,
        };
        let selftest = SelfTest { checks: vec![check], finished_unix: Some(9) };
        let notice = Notification {
            event: NotifyEvent::Filed,
            job_id: Some("a".into()),
            fingerprint: None,
            title: None,
            drive: None,
            message: "The Paper Lighthouse is in the library.".into(),
            time: 8,
        };
        for (push, read) in [
            (Push::Overview(overview(OWN)), Incoming::Overview(Box::new(overview(OWN)))),
            (Push::Progress(progress.clone()), Incoming::Progress(progress)),
            (Push::SelftestResult(selftest.clone()), Incoming::SelfTest(selftest)),
            (Push::Notice(notice.clone()), Incoming::Notice(Box::new(notice))),
            (Push::Stopping(Stopping { reason: StopReason::Restart }), Incoming::Stopping(StopReason::Restart)),
        ] {
            assert_eq!(incoming(&line(push), OWN), read);
        }
    }

    /// The names stand here once more, since the state of another version need not fit `State`.
    #[test]
    fn an_engine_works_while_a_job_is_in_the_disc_or_the_file_phase() {
        let ripping = || Box::new(State::Ripping);
        let states = [
            State::Detected,
            State::Fingerprinted,
            State::Scanned,
            State::Planned { mode: Mode::Direct },
            State::Ripping,
            State::Copying,
            State::RipVerified { after_copy: false },
            State::Ejected { after_copy: false },
            State::Inspecting,
            State::Decided { approved: None },
            State::Remuxing,
            State::Verified,
            State::Filed,
            State::NeedsReview { held: Held::DispositionGate },
            State::Extracting,
            State::AwaitingShare { return_to: ripping() },
            State::AwaitingSpace { return_to: ripping() },
            State::AwaitingMakeMkv { return_to: ripping() },
            State::AwaitingNetwork { return_to: ripping() },
            State::AwaitingLookup { return_to: ripping() },
            State::AwaitingTool { return_to: ripping() },
            State::Failed { class: FailureClass::Unknown, from: ripping() },
            State::Discarded,
        ];
        for state in states {
            let in_work = state.is_disc_phase() || state.is_file_phase();
            let jobs = vec![job("a", State::Filed), job("b", state.clone())];
            let read = incoming(&line(Push::Snapshot(snapshot("0.3.0", jobs))), OWN);
            assert_eq!(read, other(Some("0.3.0"), true, in_work), "{state:?}");
        }
        // A state that says more than ours, and jobs that are nothing we know.
        let jobs = |jobs: Value| changed(&line(Push::Snapshot(snapshot("0.3.0", Vec::new()))), |message| {
            message["payload"]["jobs"] = jobs;
        });
        let more = jobs(json!([{"id": "a", "state": {"state": "Planned", "mode": "sideways", "since": 4}}]));
        assert_eq!(incoming(&more, OWN), other(Some("0.3.0"), true, true));
        assert_eq!(incoming(&jobs(json!([7, {"state": 7}, {}])), OWN), other(Some("0.3.0"), true, false));
    }
}
