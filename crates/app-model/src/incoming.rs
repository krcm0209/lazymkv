//! What one line of the engine's pipe means to the app (design part 7.3; Ruling SP-R7). The version comes first: an
//! engine of another version may send what this app cannot read, or what it would read wrongly.

use std::fmt;

use lazymkv_core::ipc::{engine_version, read_reply, Envelope, JobUpdate, Notification, Overview, Progress, Reply,
    SelfTest, Snapshot, StopReason, Stopping, PROTOCOL_VERSION};
use lazymkv_core::refusal::RefusalCode;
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
    /// Everything the engine has.
    Snapshot(Box<Snapshot>),
    /// All of that but the jobs.
    Overview(Box<Overview>),
    /// A job changed.
    Job(Box<JobUpdate>),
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
        result: Result<Value, Refused>,
    },
    /// Nothing for the app: a kind of message it does not use, or a line it cannot read.
    Unknown,
}

/// Why the engine refused a request: its sentence and, when it says them, what is wrong and where, so that the app can
/// show the sentence at the place it speaks of. Its `Debug` shows no sentence, since the engine's can hold a job's ID
/// or a path.
#[derive(Clone, PartialEq)]
pub struct Refused {
    /// The sentence.
    pub message: String,
    /// What is wrong, in one word. [`RefusalCode::Other`] for a word that this app does not know.
    pub code: Option<RefusalCode>,
    /// The place the sentence speaks of: an answer's ID or a title's key. It can be one that the page does not show.
    /// Then the sentence stands without a place.
    pub about: Option<String>,
}

impl fmt::Debug for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Refused").field("code", &self.code).finish_non_exhaustive()
    }
}

/// Reads one line of the engine, for an app of the version `own_version`.
pub fn incoming(line: &str, own_version: &str) -> Incoming {
    match read_reply(line) {
        Ok(Reply::Ok { id: Some(id), result }) => Incoming::Answer { id, result: Ok(result) },
        Ok(Reply::Error { id: Some(id), message, code, about, .. }) => {
            Incoming::Answer { id, result: Err(Refused { message, code, about }) }
        }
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
        "snapshot" => from_value(payload).map(Incoming::Snapshot),
        "overview" => from_value(payload).map(Incoming::Overview),
        "job_update" => from_value(payload).map(Incoming::Job),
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
            Incoming::Answer { id, result: Err(Refused { message, code: None, about: None }) }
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use lazymkv_core::check_text::CheckCode;
    use lazymkv_core::ipc::{error_line, push_line, reply_error, reply_ok, EngineInfo, JobSummary, OutputStream, Push,
        SelfTestCheck};
    use lazymkv_core::job::{FailureClass, Held, NotifyEvent, State};
    use lazymkv_core::plan::Mode;
    use lazymkv_core::refusal::Refusal;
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
            keep_news: None,
            discs_waiting: Vec::new(),
            engine: EngineInfo { version: version.into(), started_unix: 7 },
            drives: Vec::new(),
            new_version: None,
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
            plain: None,
            disc: None,
            answered: false,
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
        let refused = error_line(Some(4), "protocol version 1 is not supported");
        let expected = |result: Result<Value, &str>| {
            let result = result.map_err(|message| Refused { message: message.into(), code: None, about: None });
            Incoming::Answer { id: 4, result }
        };
        for line in [refused.clone(), foreign(refused)] {
            assert_eq!(incoming(&line, OWN), expected(Err("protocol version 1 is not supported")));
        }
        let taken = reply_ok(Some(4), json!({"bytes": 5}));
        for line in [taken.clone(), foreign(taken)] {
            assert_eq!(incoming(&line, OWN), expected(Ok(json!({"bytes": 5}))));
        }
        // A refusal without words is one all the same.
        assert_eq!(incoming(r#"{"v":2,"type":"error","id":4}"#, OWN), expected(Err("")));
        // An answer to nobody's request.
        assert_eq!(incoming(&error_line(None, "the line is not a JSON message"), OWN), Incoming::Unknown);
    }

    #[test]
    fn a_refusal_keeps_its_code_and_its_place() {
        let refused = |code, about: Option<&str>| {
            let message = "Choose a name for this version.".to_string();
            let result = Err(Refused { message, code, about: about.map(str::to_string) });
            Incoming::Answer { id: 4, result }
        };
        let refusal = Refusal::new(RefusalCode::VersionNeedsName, "Choose a name for this version.").about("identity");
        let placed = reply_error(Some(4), &refusal, &[]);
        assert_eq!(incoming(&placed, OWN), refused(Some(RefusalCode::VersionNeedsName), Some("identity")));
        let bare = error_line(Some(4), "Choose a name for this version.");
        assert_eq!(incoming(&bare, OWN), refused(None, None));
        let newer = changed(&placed, |message| message["payload"]["code"] = json!("a_word_of_a_newer_engine"));
        assert_eq!(incoming(&newer, OWN), refused(Some(RefusalCode::Other), Some("identity")));
        // Of an engine with another protocol only the text is read: its code may mean something else.
        let foreign = changed(&placed, |message| message["v"] = json!(2));
        assert_eq!(incoming(&foreign, OWN), refused(None, None));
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
    fn every_message_of_our_engine_is_read() {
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
            plain: None,
        };
        let expects = JobSummary { expected_disc_out_unix: Some(100), ..job("a", State::Ripping) };
        let snapshot = snapshot(OWN, vec![expects.clone(), job("b", State::Filed)]);
        let update = JobUpdate { summary: expects, plan: None, collisions: None };
        for (push, read) in [
            (Push::Snapshot(snapshot.clone()), Incoming::Snapshot(Box::new(snapshot))),
            (Push::JobUpdate(update.clone()), Incoming::Job(Box::new(update))),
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
