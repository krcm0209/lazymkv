//! `Pipe` over the pipe in memory: what goes out, what is told, and that nothing makes the caller wait.

use std::io::{self, BufRead, Write};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use lazymkv_app_model::incoming::Incoming;
use lazymkv_app_model::link::LinkCommand;
use lazymkv_app_model::pipe::{Ids, Pipe, PipeEvent};
use lazymkv_app_model::session::{Command, Event, Session};
use lazymkv_core::ipc::{
    parse_request, push_line, reply_ok, ClientKind, EngineInfo, Overview, Progress, Push, Request, SelfTest, Snapshot,
    StopReason, Stopping,
};
use lazymkv_core::settings::Settings;
use lazymkv_core::VERSION;
use lazymkv_platform::fakes::{MemoryConnector, MemoryIpc};
use lazymkv_platform::{ConnectError, IpcConnector, IpcStream, IpcTransport};
use serde_json::{json, Value};

/// How long a test waits for what must come, and in what time a call that does not block is over, also on a runner that
/// is busy. Only a test that fails waits so long.
const COMES: Duration = Duration::from_secs(20);
/// How long a test listens for what must not come.
const SILENT: Duration = Duration::from_millis(100);

/// A pipe over `connector`, and what it tells.
fn pipe(connector: impl IpcConnector + Send + 'static) -> (Pipe, Receiver<PipeEvent>) {
    let (sender, told) = channel();
    let pipe = Pipe::new(Box::new(connector), move |event| {
        let _ = sender.send(event);
    });
    (pipe, told)
}

/// The engine's end of a connection. A thread reads it, so that a test whose line never comes fails and does not hang.
struct Engine {
    writer: Box<dyn Write + Send>,
    lines: Receiver<String>,
}

impl Engine {
    /// The next connection to `ipc`.
    fn accept(ipc: &MemoryIpc) -> Engine {
        let IpcStream { reader, writer } = ipc.accept().unwrap();
        let (sender, lines) = channel();
        thread::spawn(move || reader.lines().map_while(Result::ok).try_for_each(|line| sender.send(line)));
        Engine { writer, lines }
    }

    /// The next line; None at the end of what the app sends.
    fn line(&self) -> Option<String> {
        match self.lines.recv_timeout(COMES) {
            Ok(line) => Some(line),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => panic!("neither a line nor the end came"),
        }
    }

    /// The next line as the engine reads it.
    fn request(&self) -> Result<(Option<u64>, Request), String> {
        parse_request(&self.line().expect("a line"))
    }

    fn say(&mut self, push: Push) {
        self.writer.write_all(format!("{}\n", push_line(&push, None)).as_bytes()).unwrap();
    }

    fn answer(&mut self, id: u64, payload: Value) {
        self.writer.write_all(format!("{}\n", reply_ok(Some(id), payload)).as_bytes()).unwrap();
    }
}

/// A connected pipe, the engine's end of the connection, and what the pipe tells after `Connected`.
fn connected(ipc: &MemoryIpc, connector: MemoryConnector) -> (Pipe, Engine, Receiver<PipeEvent>) {
    let (pipe, told) = pipe(connector);
    pipe.connect();
    assert_eq!(next(&told), PipeEvent::Connected);
    (pipe, Engine::accept(ipc), told)
}

fn next(told: &Receiver<PipeEvent>) -> PipeEvent {
    told.recv_timeout(COMES).expect("the pipe tells something")
}

/// Fails when the pipe still tells something.
fn nothing_more(told: &Receiver<PipeEvent>) {
    match told.recv_timeout(SILENT) {
        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        Ok(event) => panic!("the pipe told {event:?}"),
    }
}

fn progress(fraction: f64) -> Progress {
    Progress {
        job: "a".into(),
        step: "RipTitle".into(),
        title: None,
        fraction,
        overall: None,
        part: None,
        limit_s: None,
    }
}

/// A connector whose `connect` waits for a permit, as the real one waits for a busy pipe.
struct Slow {
    permits: Receiver<()>,
    connector: MemoryConnector,
}

impl IpcConnector for Slow {
    fn connect(&self) -> Result<IpcStream, ConnectError> {
        let _ = self.permits.recv();
        self.connector.connect()
    }
}

/// A connector to an engine that never reads: each write waits, as one into a full pipe does. `writes` tells that the
/// first one has begun, and the writes go on once the test drops the other end of `goes_on`.
struct Stuck {
    writes: Sender<()>,
    goes_on: Arc<Mutex<Receiver<()>>>,
    connector: MemoryConnector,
}

struct StuckWriter {
    writes: Sender<()>,
    goes_on: Arc<Mutex<Receiver<()>>>,
}

impl IpcConnector for Stuck {
    fn connect(&self) -> Result<IpcStream, ConnectError> {
        let IpcStream { reader, .. } = self.connector.connect()?;
        let writer = StuckWriter { writes: self.writes.clone(), goes_on: Arc::clone(&self.goes_on) };
        Ok(IpcStream { reader, writer: Box::new(writer) })
    }
}

impl Write for StuckWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let _ = self.writes.send(());
        let _ = self.goes_on.lock().unwrap().recv();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn numbers_are_given_once() {
    let mut ids = Ids::new();
    assert_eq!([ids.next(), ids.next(), ids.next()], [1, 2, 3]);
}

#[test]
fn hello_goes_out_first() {
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, told) = pipe(connector);
    // Nobody listens yet, so this goes nowhere: it must not go out before `hello` later.
    pipe.send("retry", 1, json!({"job": "a"}));
    pipe.connect();
    assert_eq!(next(&told), PipeEvent::Connected);
    pipe.send("hello", 2, json!({"client": "app", "version": "0.1.0"}));
    pipe.send("retry", 3, json!({"job": "b"}));
    let engine = Engine::accept(&ipc);
    let hello = Request::Hello { client: ClientKind::App, version: "0.1.0".into() };
    assert_eq!(engine.request(), Ok((Some(2), hello)));
    assert_eq!(engine.request(), Ok((Some(3), Request::Retry { job: "b".into() })));
}

#[test]
fn lines_arrive_in_order() {
    let (ipc, connector) = MemoryIpc::new();
    let (_pipe, mut engine, told) = connected(&ipc, connector);
    for count in 0..100 {
        engine.say(Push::Progress(progress(f64::from(count) / 100.0)));
    }
    for count in 0..100 {
        assert_eq!(next(&told), PipeEvent::Came(Incoming::Progress(progress(f64::from(count) / 100.0))));
    }
}

#[test]
fn a_closed_pipe_is_told_once() {
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, mut engine, told) = connected(&ipc, connector);
    engine.say(Push::Stopping(Stopping { reason: StopReason::Restart }));
    drop(engine);
    assert_eq!(next(&told), PipeEvent::Came(Incoming::Stopping(StopReason::Restart)));
    assert_eq!(next(&told), PipeEvent::Lost);
    pipe.send("retry", 1, json!({"job": "a"}));
    pipe.disconnect();
    nothing_more(&told);
    // And it can be opened again.
    pipe.connect();
    assert_eq!(next(&told), PipeEvent::Connected);
}

#[test]
fn a_connection_that_does_not_open_is_told_with_its_reason() {
    for error in [ConnectError::NotRunning, ConnectError::Refused, ConnectError::NotElevated] {
        let (pipe, told) = pipe(MemoryConnector::failing(error));
        for _ in 0..2 {
            pipe.connect();
            assert_eq!(next(&told), PipeEvent::NoConnection(error));
        }
        nothing_more(&told);
    }
}

#[test]
fn a_send_to_a_pipe_that_does_not_read_does_not_block() {
    let (ipc, connector) = MemoryIpc::new();
    let ((writes, begun), (go_on, goes_on)) = (channel(), channel());
    let stuck = Stuck { writes, goes_on: Arc::new(Mutex::new(goes_on)), connector };
    let (pipe, told) = pipe(stuck);
    pipe.connect();
    assert_eq!(next(&told), PipeEvent::Connected);
    let engine = Engine::accept(&ipc);
    let started = Instant::now();
    for id in 0..1000 {
        pipe.send("retry", id, json!({"job": "a"}));
    }
    assert!(started.elapsed() < COMES, "{:?}", started.elapsed());
    begun.recv_timeout(COMES).expect("the first write begins");
    // The other calls do not wait for that write either, and lines still arrive.
    let started = Instant::now();
    pipe.disconnect();
    drop(pipe);
    assert!(started.elapsed() < COMES, "{:?}", started.elapsed());
    drop((go_on, engine));
}

#[test]
fn a_slow_connect_does_not_block_and_an_old_one_is_not_told() {
    let (ipc, connector) = MemoryIpc::new();
    let (permit, permits) = channel();
    let (pipe, told) = pipe(Slow { permits, connector });
    let started = Instant::now();
    pipe.connect();
    pipe.disconnect();
    pipe.connect();
    pipe.send("retry", 1, json!({"job": "a"}));
    assert!(started.elapsed() < COMES, "{:?}", started.elapsed());
    // Both looks at the pipe end well. Only the second one is wanted, and the first one's connection is closed.
    permit.send(()).unwrap();
    permit.send(()).unwrap();
    assert_eq!(next(&told), PipeEvent::Connected);
    nothing_more(&told);
    let engines = [Engine::accept(&ipc), Engine::accept(&ipc)];
    pipe.send("retry", 2, json!({"job": "b"}));
    drop(pipe);
    let mut read = engines.map(|engine| engine.line());
    read.sort();
    let [None, Some(request)] = &read else { panic!("{read:?}") };
    assert_eq!(parse_request(request), Ok((Some(2), Request::Retry { job: "b".into() })));
}

#[test]
fn a_connection_given_up_while_it_opens_is_closed_again() {
    let (ipc, connector) = MemoryIpc::new();
    let (permit, permits) = channel();
    let (pipe, told) = pipe(Slow { permits, connector });
    pipe.connect();
    pipe.disconnect();
    permit.send(()).unwrap();
    assert_eq!(Engine::accept(&ipc).line(), None);
    nothing_more(&told);
}

/// The reading thread cannot be woken while the engine says nothing: it must not be in the way of the next one.
#[test]
fn a_new_connection_does_not_wait_for_the_old_ones_read() {
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, mut old, told) = connected(&ipc, connector);
    pipe.disconnect();
    assert_eq!(old.line(), None); // the app's end is closed, and `old` still holds the engine's
    pipe.connect();
    assert_eq!(next(&told), PipeEvent::Connected);
    let mut new = Engine::accept(&ipc);
    // What the old one still says is not told, and neither is its end.
    old.say(Push::Progress(progress(0.1)));
    drop(old);
    new.say(Push::Progress(progress(0.2)));
    assert_eq!(next(&told), PipeEvent::Came(Incoming::Progress(progress(0.2))));
    nothing_more(&told);
    // The old one's end takes nothing from the new one.
    pipe.send("retry", 1, json!({"job": "a"}));
    assert_eq!(new.request(), Ok((Some(1), Request::Retry { job: "a".into() })));
}

#[test]
fn a_dropped_pipe_closes_its_connection_and_tells_nothing() {
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, engine, told) = connected(&ipc, connector);
    let started = Instant::now();
    drop(pipe);
    assert!(started.elapsed() < COMES, "{:?}", started.elapsed());
    assert_eq!(engine.line(), None);
    drop(engine);
    nothing_more(&told);
    // Its thread has ended with the connection, and with it went the last way to tell anything.
    assert_eq!(told.recv_timeout(COMES), Err(RecvTimeoutError::Disconnected));
}

#[test]
fn a_line_that_is_no_text_does_not_end_the_connection() {
    let (ipc, connector) = MemoryIpc::new();
    let (_pipe, mut engine, told) = connected(&ipc, connector);
    engine.writer.write_all(b"\xff\xfe\n").unwrap();
    engine.say(Push::Progress(progress(0.5)));
    assert_eq!(next(&told), PipeEvent::Came(Incoming::Unknown));
    assert_eq!(next(&told), PipeEvent::Came(Incoming::Progress(progress(0.5))));
}

/// Every request that the page's buttons and the connection send.
#[test]
fn every_request_is_one_the_engine_takes() {
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, engine, _told) = connected(&ipc, connector);
    let mut ids = Ids::new();
    let (of_a_job, job) = (json!({"job": "a"}), || "a".to_string());
    for (kind, payload, request) in [
        ("hello", json!({"client": "app", "version": "0.1.0"}),
            Request::Hello { client: ClientKind::App, version: "0.1.0".into() }),
        ("retry", of_a_job.clone(), Request::Retry { job: job() }),
        ("cancel", of_a_job.clone(), Request::Cancel { job: job() }),
        ("discard", of_a_job.clone(), Request::Discard { job: job(), remember: None, stamp: None }),
        ("discard_preview", of_a_job.clone(), Request::DiscardPreview { job: job() }),
        ("rip_again", of_a_job, Request::RipAgain { job: job() }),
        ("run_selftest", json!({"names": []}), Request::RunSelftest { names: Vec::new() }),
        ("run_selftest", json!({"names": ["java"]}), Request::RunSelftest { names: vec!["java".into()] }),
        ("shutdown", json!({"force": false, "reason": "restart"}),
            Request::Shutdown { force: false, wait: false, reason: StopReason::Restart }),
        ("ui_quit", json!({}), Request::UiQuit),
    ] {
        let id = ids.next();
        pipe.send(kind, id, payload);
        assert_eq!(engine.request(), Ok((Some(id), request)), "{kind}");
    }
}

/// The two as the app puts them together: from the first look at the pipe to the last word.
#[test]
fn a_session_speaks_through_the_pipe() {
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, told) = pipe(connector);
    let mut session = Session::new();
    let mut on = |event: Event| -> Vec<Command> {
        session.on(event, 1_000).into_iter().filter_map(|command| command.at_pipe(&pipe)).collect()
    };
    let left = on(Event::Tick);
    assert!(matches!(left[..], [Command::TickIn(_)]), "{left:?}");
    assert_eq!(on(Event::Pipe(next(&told))), []);
    let mut engine = Engine::accept(&ipc);
    let hello = Request::Hello { client: ClientKind::App, version: VERSION.into() };
    assert_eq!(engine.request(), Ok((Some(1), hello)));

    let overview = Overview {
        settings: Settings::default(),
        problems: Vec::new(),
        secrets: Default::default(),
        selftest: SelfTest::default(),
        keep_open: Vec::new(),
        keep_news: None,
        discs_waiting: Vec::new(),
        engine: EngineInfo { version: VERSION.into(), started_unix: 900 },
        drives: Vec::new(),
        new_version: None,
    };
    engine.say(Push::Snapshot(Snapshot { jobs: Vec::new(), overview }));
    assert_eq!(on(Event::Pipe(next(&told))), [Command::Log("connected")]);

    let left = on(Event::Close);
    assert!(matches!(left[..], [Command::TimeUpIn(_)]), "{left:?}");
    let Ok((Some(quit), Request::UiQuit)) = engine.request() else { panic!("the engine hears that the app ends") };
    engine.writer.write_all(format!("{}\n", reply_ok(Some(quit), json!(null))).as_bytes()).unwrap();
    assert_eq!(on(Event::Pipe(next(&told))), [Command::End]);
}

/// Nobody looks at the app for a night, and the engine tells of its work all the while: nothing of it is lost, the
/// connection stays, and the first press of the morning has its answer.
#[test]
fn a_page_open_over_night_keeps_its_connection() {
    const PUSHES: u32 = 5000;
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, mut engine, told) = connected(&ipc, connector);
    let id = |request: Result<(Option<u64>, Request), String>| match request {
        Ok((Some(id), request)) => (id, request),
        other => panic!("a request with a number, not {other:?}"),
    };
    pipe.send("review", 1, json!({"job": "job-1", "all": true}));
    assert!(matches!(id(engine.request()), (1, Request::Review { .. })));
    let document = json!({"format": "the document"});
    engine.answer(1, document.clone());
    assert_eq!(next(&told), PipeEvent::Came(Incoming::Answer { id: 1, result: Ok(document) }));

    // The engine's lines go out whether or not somebody takes them here.
    for count in 0..PUSHES {
        engine.say(Push::Progress(progress(f64::from(count) / f64::from(PUSHES))));
    }
    pipe.send("review_action", 2, json!({"job": "job-1", "action": "approve"}));
    assert!(matches!(id(engine.request()), (2, Request::ReviewAction { .. })));
    engine.answer(2, json!(null));

    for count in 0..PUSHES {
        let push = progress(f64::from(count) / f64::from(PUSHES));
        assert_eq!(next(&told), PipeEvent::Came(Incoming::Progress(push)));
    }
    assert_eq!(next(&told), PipeEvent::Came(Incoming::Answer { id: 2, result: Ok(json!(null)) }));
    nothing_more(&told);
}

/// What the pipe does not do is given back as it was, and what it does is done once.
#[test]
fn a_command_that_is_not_for_the_pipe_is_left() {
    let (ipc, connector) = MemoryIpc::new();
    let (pipe, told) = pipe(connector);
    let others = [Command::Link(LinkCommand::RunEngine), Command::TakeNamesBack, Command::Log("lost"), Command::End];
    for command in others {
        assert_eq!(command.clone().at_pipe(&pipe), Some(command));
    }
    nothing_more(&told);
    assert_eq!(Command::Link(LinkCommand::Connect).at_pipe(&pipe), None);
    assert_eq!(next(&told), PipeEvent::Connected);
    let engine = Engine::accept(&ipc);
    assert_eq!(Command::Link(LinkCommand::Disconnect).at_pipe(&pipe), None);
    assert_eq!(engine.line(), None);
    nothing_more(&told);
}
