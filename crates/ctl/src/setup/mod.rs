//! `lazymkvctl setup` (the installer's design, part 5.6): what the Windows installer asks before it changes anything,
//! how it ends lazymkv before it replaces the files and starts it afterwards, and what a removal takes away beside the
//! files. The decisions are here and not in its script, so that every system tests them. Each command prints one
//! sentence on standard output, which Setup shows, or one for each thing that `setup undo` left, and gives an exit
//! code. It is not a command for users, so the README does not name it.

use std::cell::Cell;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use lazymkv_core::ipc::STOPPING;
use lazymkv_dev::Args;
use lazymkv_platform::setup::SetupPc;
use lazymkv_platform::IpcConnector;
use serde_json::Value;

use self::answer::{end_asked, AnswerFile};
use self::start::{start, Started};
use self::stop::{stop, How, Stopped};
use self::undo::undo;
use crate::engine_cmds::unrecognized;
use crate::peer::{Failure, Peer};
use crate::{argument_error, Env};

mod answer;
mod check;
mod start;
mod stop;
mod undo;

/// How often `setup stop` and `setup start` look which programs run.
const LOOK: Duration = Duration::from_millis(500);
/// How often a stop with `--answer` looks whether Setup asks for its end.
const END_LOOK: Duration = Duration::from_millis(250);
/// How long an engine has to send its snapshot, which it does at once when it is there.
const SNAPSHOT: Duration = Duration::from_secs(10);

/// The way to the engine, which a question's own thread uses.
type Connector = Arc<dyn IpcConnector + Send + Sync>;

/// What the commands need from the machine; `main.rs` builds it on Windows, the tests build their own.
pub struct SetupNeeds<'a> {
    /// The PC.
    pub pc: &'a dyn SetupPc,
    /// The way to the engine, for questions that each run on a thread of their own.
    pub connector: Connector,
}

/// What came of a question to the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Its `ok`.
    Done,
    /// Its `error`, with the text.
    Refused(String),
    /// An engine was there, and the connection broke before its answer was whole: it ended or crashed.
    BrokeOff,
    /// No engine is there, it did not answer in time, or it is about to end.
    Nobody,
}

/// The engine, asked over the pipe. `OverPipe` is the real one. Each question runs on a thread of its own, on a
/// connection of its own, and begins with the snapshot that a running engine sends to each new client. Without it in
/// 10 seconds the answer is `Nobody`.
pub(crate) trait Engine {
    /// Sends the request `shutdown`. `most` counts from the snapshot on. None, for `--wait` alone, waits without limit.
    fn shutdown(&self, payload: &Value, most: Option<Duration>) -> Answer;
    /// The version that the engine's snapshot names. None when none came within `most`, or it names none.
    fn version(&self, most: Duration) -> Option<String>;
}

/// A connection whose snapshot is read, and the version that the snapshot names.
type Greeted = (Peer, Option<String>);

/// The engine behind a connector. Its threads end with the program at the latest. An engine can be there and say
/// nothing for minutes, so what is still out after its time is kept, and the next question goes on waiting for it. So
/// no more than one thread waits for a snapshot, and one for the answer to a payload.
struct OverPipe {
    connector: Connector,
    /// `SNAPSHOT`, or less in a test.
    snapshot: Duration,
    /// The snapshot that is still out.
    greeting: Cell<Option<Receiver<Greeted>>>,
    /// The answer that is still out, and the payload that it is for.
    question: Cell<Option<(Value, Receiver<Answer>)>>,
}

impl OverPipe {
    fn new(connector: Connector) -> OverPipe {
        OverPipe { connector, snapshot: SNAPSHOT, greeting: Cell::default(), question: Cell::default() }
    }

    /// A connection to an engine that is there. None when no snapshot came within `most`.
    fn greeted(&self, most: Duration) -> Option<Greeted> {
        let greeting = self.greeting.take().unwrap_or_else(|| {
            let connector = Arc::clone(&self.connector);
            apart(move || {
                let mut peer = Peer::connect(Some(&*connector)).ok()?;
                let version = peer.engine_version().ok()?;
                Some((peer, version))
            })
        });
        came(greeting, Some(most)).map_err(|still| self.greeting.set(still)).ok()
    }
}

impl Engine for OverPipe {
    fn shutdown(&self, payload: &Value, most: Option<Duration>) -> Answer {
        let out = self.question.take().filter(|(asked, _)| asked == payload);
        let answer = match out {
            Some((_, answer)) => answer,
            None => {
                let Some((mut peer, _)) = self.greeted(self.snapshot) else { return Answer::Nobody };
                let payload = payload.clone();
                let ask = move || match peer.ask("shutdown", payload) {
                    Ok(_) => Answer::Done,
                    Err(Failure::Refused { message, .. }) if message == STOPPING => Answer::Nobody,
                    Err(Failure::Refused { message, .. }) => Answer::Refused(message),
                    Err(Failure::Gone(_)) => Answer::BrokeOff,
                };
                apart(|| Some(ask()))
            }
        };
        came(answer, most).unwrap_or_else(|still| {
            self.question.set(still.map(|answer| (payload.clone(), answer)));
            Answer::Nobody
        })
    }

    fn version(&self, most: Duration) -> Option<String> {
        self.greeted(most)?.1
    }
}

/// Runs `find` on a thread of its own, which does not keep the program from ending: what it finds comes out of the
/// receiver. When it finds nothing, or no thread can be started, the receiver's other end is gone.
fn apart<T: Send + 'static>(find: impl FnOnce() -> Option<T> + Send + 'static) -> Receiver<T> {
    let (found, receiver) = channel();
    let work = move || {
        if let Some(what) = find() {
            // Nobody waits for it any more when this fails.
            let _ = found.send(what);
        }
    };
    let _ = thread::Builder::new().name("lazymkv-setup".into()).spawn(work);
    receiver
}

/// What comes out of `receiver` within `most`, or without a limit when that is None. Err when nothing came: with the
/// receiver when it may still come, and with None when its other end is gone.
fn came<T>(receiver: Receiver<T>, most: Option<Duration>) -> Result<T, Option<Receiver<T>>> {
    let found = match most {
        Some(most) => receiver.recv_timeout(most),
        None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
    };
    found.map_err(|error| match error {
        RecvTimeoutError::Timeout => Some(receiver),
        RecvTimeoutError::Disconnected => None,
    })
}

/// `setup`, for the Windows installer. Exit 0 when it is done, 1 with the reason when not, 2 for an argument error, and
/// 4 off Windows.
/// - `check [--installed VERSION]` or `check --remove`: whether lazymkv can be installed or removed. The version to
///   install is this program's own, since Setup runs the new lazymkvctl from its own temporary folder.
/// - `who`: the name of the user of this program, which Setup shows. With Windows' Administrator protection it is not
///   that of the hidden account that the program runs as. It needs no administrator rights and changes nothing.
/// - `stop [--wait | --force] [--remove] [--watch PID] [--answer FILE]`: ends lazymkv, for an update or, with
///   `--remove`, a removal. Exit 3 when it works on a disc and neither `--wait` nor `--force` was given. When the
///   program PID ends, which is Setup, this one ends at once, so that nothing waits for the engine any more (TS-R22).
///   With `--answer`, FILE also gets the exit code and the sentence, and the program ends the same way when FILE.end is
///   there.
/// - `start`: starts the engine and waits until it answers.
/// - `undo [--all]`: deletes what agent mode set up and the app's folder, and with `--all` also the passwords, the logs
///   of agent mode and the data folder. Exit 1 when something is left, with a line for each thing.
/// - `forget`: deletes the passwords of the account that runs it. It needs no administrator rights: with
///   Administrator protection `undo` starts it as the user.
pub(crate) fn run(argv: &[String], env: Env, needs: Option<SetupNeeds>) -> i32 {
    let words = argv.get(2..).unwrap_or_default();
    let command = match argv.get(1).map(String::as_str) {
        Some("check") => read_check(words).map(Command::Check).map_err(|message| ("setup check", message)),
        Some("who") => unrecognized(words).map(|()| Command::Who).map_err(|message| ("setup who", message)),
        Some("stop") => read_stop(words).map_err(|message| ("setup stop", message)),
        Some("start") => unrecognized(words).map(|()| Command::Start).map_err(|message| ("setup start", message)),
        Some("undo") => read_undo(words).map_err(|message| ("setup undo", message)),
        Some("forget") => unrecognized(words).map(|()| Command::Forget).map_err(|message| ("setup forget", message)),
        Some(other) => Err(("setup", format!("unknown command {other}"))),
        None => {
            let message = "the following arguments are required: check, who, stop, start, undo or forget";
            Err(("setup", message.to_string()))
        }
    };
    let command = match command {
        Ok(command) => command,
        Err((name, message)) => return argument_error(env.err, name, &message),
    };
    let Some(needs) = needs else {
        let _ = writeln!(env.err, "lazymkvctl: setup works on Windows only");
        return 4;
    };
    let (code, sentence) = match command {
        Command::Check(asked) => run_check(needs.pc, asked),
        Command::Who => run_who(needs.pc),
        Command::Stop { how, removal, watch, answer: None } => run_stop(needs, how, removal, watch),
        Command::Stop { how, removal, watch, answer: Some(file) } => {
            // It leaves the answer empty.
            let end = || std::process::exit(1);
            answered_stop(needs, how, removal, watch, file, env.err, end)
        }
        Command::Start => run_start(needs),
        Command::Undo { all } => run_undo(needs.pc, all),
        Command::Forget => run_forget(needs.pc),
    };
    let _ = writeln!(env.out, "{sentence}");
    code
}

/// One command of `setup`.
enum Command {
    Check(Check),
    Who,
    Stop {
        how: How,
        /// Whether lazymkv is to be removed, and not to be replaced by another version.
        removal: bool,
        /// The number of the program whose end ends this one.
        watch: Option<u32>,
        /// The file that gets the answer too.
        answer: Option<PathBuf>,
    },
    Start,
    Undo {
        /// Whether the user's own data goes too.
        all: bool,
    },
    Forget,
}

fn run_check(pc: &dyn SetupPc, asked: Check) -> (i32, String) {
    let (checked, passed) = match asked {
        Check::Removal => (check::check_removal(pc), "lazymkv can be removed."),
        Check::Installation { installed } => {
            let checked = check::check(pc, env!("CARGO_PKG_VERSION"), installed.as_deref());
            (checked, "lazymkv can be installed.")
        }
    };
    match checked {
        Ok(()) => (0, passed.to_string()),
        Err(sentence) => (1, sentence),
    }
}

fn run_who(pc: &dyn SetupPc) -> (i32, String) {
    match check::who(pc) {
        Ok(name) => (0, name),
        Err(sentence) => (1, sentence),
    }
}

/// `run_stop` for a Setup that reads the answer from `file` and can ask for the end beside it. `end` ends the program,
/// as the end of Setup does in `run_stop`.
fn answered_stop(
    needs: SetupNeeds,
    how: How,
    removal: bool,
    watch: Option<u32>,
    file: PathBuf,
    err: &mut dyn Write,
    end: impl FnOnce() + Send + 'static,
) -> (i32, String) {
    let answer = match AnswerFile::open(&file) {
        Ok(answer) => answer,
        Err(reason) => return (1, format!("lazymkv could not write its answer for Setup: {reason}")),
    };
    if end_asked(&file) {
        end();
        return (1, "Setup asked for the end.".to_string());
    }
    // It looks until `answered` is dropped.
    let (answered, waiting) = channel::<()>();
    let look = move || {
        while waiting.recv_timeout(END_LOOK) == Err(RecvTimeoutError::Timeout) {
            if end_asked(&file) {
                return end();
            }
        }
    };
    let (code, sentence) = match thread::Builder::new().name("lazymkv-setup-end".into()).spawn(look) {
        Ok(looker) => {
            let stopped = run_stop(needs, how, removal, watch);
            // Nobody looks any more when the answer says that it is done.
            drop(answered);
            let _ = looker.join();
            stopped
        }
        Err(error) => (1, format!("lazymkv could not watch Setup: {error}")),
    };
    if let Err(error) = answer.give(code, &sentence) {
        let _ = writeln!(err, "lazymkvctl: the answer for Setup was not written: {error}");
    }
    (code, sentence)
}

fn run_stop(needs: SetupNeeds, how: How, removal: bool, watch: Option<u32>) -> (i32, String) {
    // The end of this program breaks the connection to the engine, which then takes a waiting stop back.
    let end = || std::process::exit(1);
    match watch.map(|pid| needs.pc.when_ended(pid, Box::new(end))) {
        None | Some(Ok(true)) => {}
        Some(Ok(false)) => return (1, "Setup has ended.".to_string()),
        Some(Err(detail)) => return (1, format!("lazymkv could not watch Setup: {detail}")),
    }
    match stop(needs.pc, &OverPipe::new(needs.connector), how, !removal) {
        Stopped::Done => (0, "lazymkv has stopped.".to_string()),
        Stopped::Busy => {
            let next = if removal { "removal" } else { "update" };
            let sentence = format!(
                "lazymkv is working on a disc. It can finish the step it is at, and the {next} follows by itself. \
                 That can take an hour or more. Nothing is lost."
            );
            (3, sentence)
        }
        Stopped::Failed(sentence) => (1, sentence),
    }
}

fn run_start(needs: SetupNeeds) -> (i32, String) {
    match start(needs.pc, &OverPipe::new(needs.connector), env!("CARGO_PKG_VERSION")) {
        Started::Runs => (0, "lazymkv runs.".to_string()),
        Started::Starting => (0, "lazymkv is still starting.".to_string()),
        Started::Failed(reason) => (1, format!("lazymkv is installed, but it did not start. {reason}")),
    }
}

fn run_undo(pc: &dyn SetupPc, all: bool) -> (i32, String) {
    let left = undo(pc, all);
    if left.is_empty() {
        (0, "What was to be deleted is gone.".to_string())
    } else {
        (1, left.join("\n"))
    }
}

fn run_forget(pc: &dyn SetupPc) -> (i32, String) {
    match pc.forget_passwords() {
        Ok(()) => (0, "The stored passwords are gone.".to_string()),
        Err(reason) => (1, format!("The stored passwords are still there: {reason}")),
    }
}

/// What `setup check` is asked about.
enum Check {
    Installation {
        /// The version that Windows' list of apps names (TS-R18).
        installed: Option<String>,
    },
    Removal,
}

/// Reads the words after `setup check`. Err is the message of an argument error.
fn read_check(words: &[String]) -> Result<Check, String> {
    let mut args = Args::new(words, &["--installed", "--remove"]);
    let removal = args.switch("--remove");
    let installed = args.flag("--installed")?;
    let rest = args.positionals()?;
    if !rest.is_empty() {
        return Err(format!("unrecognized arguments: {}", rest.join(" ")));
    }
    match (removal, installed) {
        (true, Some(_)) => Err("argument --installed: not allowed with --remove".to_string()),
        (true, None) => Ok(Check::Removal),
        (false, installed) => Ok(Check::Installation { installed }),
    }
}

/// Reads the words after `setup stop`. Err is the message of an argument error.
fn read_stop(words: &[String]) -> Result<Command, String> {
    let mut args = Args::new(words, &["--wait", "--force", "--remove", "--watch", "--answer"]);
    let how = match (args.switch("--wait"), args.switch("--force")) {
        (true, true) => return Err("argument --wait: not allowed with argument --force".to_string()),
        (true, false) => How::Wait,
        (false, true) => How::Force,
        (false, false) => How::Ask,
    };
    let removal = args.switch("--remove");
    let number = |word: String| word.parse().map_err(|_| format!("argument --watch: invalid int value: '{word}'"));
    let watch = args.flag("--watch")?.map(number).transpose()?;
    let answer = args.flag("--answer")?.map(PathBuf::from);
    unrecognized(&args.positionals()?)?;
    Ok(Command::Stop { how, removal, watch, answer })
}

/// Reads the words after `setup undo`. Err is the message of an argument error.
fn read_undo(words: &[String]) -> Result<Command, String> {
    let mut args = Args::new(words, &["--all"]);
    let all = args.switch("--all");
    unrecognized(&args.positionals()?)?;
    Ok(Command::Undo { all })
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc::{channel, Sender, TryRecvError};
    use std::sync::{Arc, Mutex};
    use std::thread::JoinHandle;

    use lazymkv_core::ipc::{error_line, reply_ok, STOPPING};
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_dev::evidence::Ctx;
    use lazymkv_platform::fakes::{FakePc, MemoryConnector, MemoryIpc};
    use lazymkv_platform::setup::{AccountName, Running};
    use lazymkv_platform::{ConnectError, IpcStream, IpcTransport};
    use serde_json::json;

    use super::*;
    use crate::{run_with, Parts};

    pub(super) const ENGINE: Running = Running { engine: true, app: false };
    pub(super) const APP: Running = Running { engine: false, app: true };
    pub(super) const ENGINE_AND_APP: Running = Running { engine: true, app: true };

    /// How long the tests wait for something that must come.
    const SOON: Duration = Duration::from_secs(60);
    /// How long they wait for something that does not come.
    const SHORT: Duration = Duration::from_millis(30);

    /// A PC on which nothing of lazymkv runs.
    pub(super) fn idle() -> FakePc {
        fresh()
    }

    /// A PC on which `running` runs.
    pub(super) fn runs(running: Running) -> FakePc {
        fresh().until(Duration::ZERO, running)
    }

    /// `lazymkvctl <argv>` on `pc`, or on a system that is not Windows: its exit code, standard output and standard
    /// error. No engine is there.
    fn ctl(argv: &[&str], pc: Option<&FakePc>) -> (i32, String, String) {
        ctl_over(argv, pc, Arc::new(MemoryConnector::failing(ConnectError::NotRunning)))
    }

    /// `ctl` with the way to an engine.
    fn ctl_over(argv: &[&str], pc: Option<&FakePc>, connector: Connector) -> (i32, String, String) {
        let scratch = Scratch::new("ctl-setup");
        let ctx = Ctx::for_test(&scratch.0);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input: &[u8] = b"";
        let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        let env =
            Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false };
        let setup = pc.map(|pc| SetupNeeds { pc, connector });
        let code = run_with(&argv, env, Parts { setup, ..Parts::default() });
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn fresh() -> FakePc {
        FakePc::fresh(&std::env::temp_dir().join("lazymkv-test-no-such-folder"))
    }

    /// The other end of the pipe: it hands each connection to a test's function, one after the other. One that the
    /// function gives back stays open until the end.
    struct Served {
        connector: MemoryConnector,
        ipc: Arc<MemoryIpc>,
        thread: JoinHandle<usize>,
    }

    fn served(mut talk: impl FnMut(IpcStream) -> Option<IpcStream> + Send + 'static) -> Served {
        let (ipc, connector) = MemoryIpc::new();
        let ipc = Arc::new(ipc);
        let accepts = Arc::clone(&ipc);
        let thread = std::thread::spawn(move || {
            let (mut connections, mut open) = (0, Vec::new());
            while let Ok(stream) = accepts.accept() {
                connections += 1;
                open.extend(talk(stream));
            }
            connections
        });
        Served { connector, ipc, thread }
    }

    impl Served {
        /// The questions over this pipe, with `snapshot` as the limit for the snapshot.
        fn pipe(&self, snapshot: Duration) -> OverPipe {
            OverPipe { snapshot, ..OverPipe::new(Arc::new(self.connector.clone())) }
        }

        /// Ends the pipe: how many connections there were.
        fn connections(self) -> usize {
            self.ipc.close();
            self.thread.join().expect("the test's function panicked; its message is printed above")
        }
    }

    fn say(stream: &mut IpcStream, text: &str) {
        stream.writer.write_all(text.as_bytes()).unwrap();
        stream.writer.flush().unwrap();
    }

    /// Greets a client as an engine of `version` does.
    fn greet(stream: &mut IpcStream, version: &str) {
        // Such an engine may say more than this program knows, and less.
        let payload = json!({"engine": {"version": version}, "unknown": 1});
        say(stream, &format!("{}\n", json!({"v": 1, "type": "snapshot", "id": null, "payload": payload})));
    }

    /// The next request: its number, its kind and its payload.
    fn request(stream: &mut IpcStream) -> (u64, String, Value) {
        let mut line = String::new();
        stream.reader.read_line(&mut line).unwrap();
        let line: Value = serde_json::from_str(&line).unwrap();
        (line["id"].as_u64().unwrap(), line["type"].as_str().unwrap().to_string(), line["payload"].clone())
    }

    /// The kind and the payload of each request.
    type Asked = Arc<Mutex<Vec<(String, Value)>>>;

    /// An engine that answers the first request of each connection with `answer`, and what it was asked.
    fn answers(answer: impl Fn(u64) -> String + Send + 'static) -> (Served, Asked) {
        let asked = Asked::default();
        let notes = Arc::clone(&asked);
        let engine = served(move |mut stream| {
            greet(&mut stream, env!("CARGO_PKG_VERSION"));
            let (id, kind, payload) = request(&mut stream);
            notes.lock().unwrap().push((kind, payload));
            say(&mut stream, &format!("{}\n", answer(id)));
            Some(stream)
        });
        (engine, asked)
    }

    /// The three ways to ask, each with a limit that lets a test end.
    fn ways() -> [(Value, Option<Duration>); 3] {
        [
            (json!({"force": false}), Some(SOON)),
            (json!({"force": false, "wait": true}), None),
            (json!({"force": true}), Some(SOON)),
        ]
    }

    #[test]
    fn a_stop_takes_a_file_for_its_answer() {
        let words = ["--wait", "--watch", "7", "--answer", "a b.txt"].map(str::to_string);
        let Ok(Command::Stop { how: How::Wait, watch: Some(7), answer, .. }) = read_stop(&words) else {
            panic!("the words were not read")
        };
        assert_eq!(answer, Some(PathBuf::from("a b.txt")));
        assert_eq!(ctl(&["setup", "stop", "--answer"], Some(&idle())).0, 2);

        let scratch = Scratch::new("ctl-setup-stop");
        let file = scratch.0.join("a b.txt");
        let path = file.to_str().unwrap();
        let (code, out, err) = ctl(&["setup", "stop", "--answer", path], Some(&idle()));
        assert_eq!((code, out.as_str(), err.as_str()), (0, "lazymkv has stopped.\n", ""));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "0\nlazymkv has stopped.");
        // Each way to end has its answer. No program 7 runs here.
        let (code, ..) = ctl(&["setup", "stop", "--watch", "7", "--answer", path], Some(&idle()));
        assert_eq!(code, 1);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "1\nSetup has ended.");
    }

    /// `answered_stop` with `--wait` and an end that only says that it was called.
    fn waiting_stop(pc: &FakePc, connector: Connector, file: &Path, called: Sender<()>) -> (i32, String) {
        let needs = SetupNeeds { pc, connector };
        let end = move || called.send(()).unwrap();
        answered_stop(needs, How::Wait, false, None, file.to_path_buf(), &mut Vec::new(), end)
    }

    #[test]
    fn an_end_that_is_asked_for_at_the_start_asks_nothing() {
        let scratch = Scratch::new("ctl-setup-stop");
        let file = scratch.0.join("answer.txt");
        std::fs::write(scratch.0.join("answer.txt.end"), "").unwrap();
        let (engine, asked) = answers(|id| reply_ok(Some(id), json!({})));
        let (called, ended) = channel();
        let (code, _) = waiting_stop(&runs(ENGINE), Arc::new(engine.connector.clone()), &file, called);
        assert_eq!((code, ended.try_recv()), (1, Ok(())));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(engine.connections(), 0);
    }

    #[test]
    fn an_end_that_is_asked_for_while_the_stop_waits_is_heard() {
        let scratch = Scratch::new("ctl-setup-stop");
        let file = scratch.0.join("answer.txt");
        let (called, ended) = channel();
        let end_file = scratch.0.join("answer.txt.end");
        let (tell, heard) = channel();
        let engine = served(move |mut stream| {
            greet(&mut stream, "0.2.0");
            let (id, ..) = request(&mut stream);
            std::fs::write(&end_file, "").unwrap();
            // No panic here: without an answer the stop would not return, and the test would hang.
            tell.send(ended.recv_timeout(SOON)).unwrap();
            // The end of this test's program returns, so the stop needs an answer to return too.
            say(&mut stream, &format!("{}\n", error_line(Some(id), "enough")));
            Some(stream)
        });
        let said = waiting_stop(&runs(ENGINE), Arc::new(engine.connector.clone()), &file, called);
        assert_eq!(heard.try_recv(), Ok(Ok(())), "the end was called");
        assert_eq!(said, (1, "enough".to_string()));
        assert_eq!(engine.connections(), 1);
    }

    /// A late `FILE.end` must not end a program whose answer says that it is done.
    #[test]
    fn nobody_looks_for_the_end_once_the_answer_is_given() {
        let scratch = Scratch::new("ctl-setup-stop");
        let file = scratch.0.join("answer.txt");
        let (called, ended) = channel();
        let connector = Arc::new(MemoryConnector::failing(ConnectError::NotRunning));
        assert_eq!(waiting_stop(&idle(), connector, &file, called).0, 0);
        assert_eq!(ended.try_recv(), Err(TryRecvError::Disconnected), "what would end the program is gone");
    }

    #[test]
    fn a_file_that_cannot_be_made_stops_nothing() {
        let scratch = Scratch::new("ctl-setup-stop");
        let file = scratch.0.join("not there").join("x.txt");
        let (engine, asked) = answers(|id| reply_ok(Some(id), json!({})));
        let argv = ["setup", "stop", "--force", "--answer", file.to_str().unwrap()];
        let (code, out, _) = ctl_over(&argv, Some(&runs(ENGINE)), Arc::new(engine.connector.clone()));
        assert_eq!(code, 1);
        assert!(out.starts_with("lazymkv could not write its answer for Setup: "), "{out}");
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(engine.connections(), 0);
    }

    #[test]
    fn an_engine_that_takes_the_connection_and_stays_silent_is_nobody() {
        let (taken, wait) = channel();
        let engine = served(move |stream| {
            taken.send(()).unwrap();
            Some(stream)
        });
        let pipe = engine.pipe(SHORT);
        for (payload, most) in ways() {
            assert_eq!(pipe.shutdown(&payload, most), Answer::Nobody, "{payload}");
        }
        assert_eq!(pipe.version(SHORT), None);
        wait.recv_timeout(SOON).unwrap();
        assert_eq!(engine.connections(), 1, "the later questions wait for the same snapshot");
    }

    #[test]
    fn nobody_answers_where_no_engine_is() {
        let pipe = OverPipe::new(Arc::new(MemoryConnector::failing(ConnectError::NotRunning)));
        for (payload, most) in ways() {
            assert_eq!(pipe.shutdown(&payload, most), Answer::Nobody, "{payload}");
        }
        assert_eq!(pipe.version(SOON), None);
    }

    #[test]
    fn the_engines_answer_is_handed_on() {
        let (engine, asked) = answers(|id| reply_ok(Some(id), json!({})));
        let pipe = engine.pipe(SOON);
        for (payload, most) in ways() {
            assert_eq!(pipe.shutdown(&payload, most), Answer::Done, "{payload}");
        }
        let expected = ways().map(|(payload, _)| ("shutdown".to_string(), payload));
        assert_eq!(*asked.lock().unwrap(), expected);
        assert_eq!(engine.connections(), 3, "each on a connection of its own");
        let (engine, _) = answers(|id| error_line(Some(id), "a step runs"));
        let pipe = engine.pipe(SOON);
        for (payload, most) in ways() {
            assert_eq!(pipe.shutdown(&payload, most), Answer::Refused("a step runs".into()), "{payload}");
        }
        engine.connections();
    }

    /// It ends by itself, so nobody has to hear of it.
    #[test]
    fn an_engine_that_is_stopping_has_not_refused() {
        let (engine, _) = answers(|id| error_line(Some(id), STOPPING));
        let pipe = engine.pipe(SOON);
        for (payload, most) in ways() {
            assert_eq!(pipe.shutdown(&payload, most), Answer::Nobody, "{payload}");
        }
        engine.connections();
    }

    /// An engine that ends, or crashes, while it answers.
    #[test]
    fn an_answer_that_breaks_off_is_told_apart_from_nobody() {
        for part in ["", r#"{"v":1,"type":"ok","id":1,"payl"#] {
            let engine = served(move |mut stream| {
                greet(&mut stream, "0.2.0");
                request(&mut stream);
                say(&mut stream, part);
                None
            });
            let pipe = engine.pipe(SOON);
            for (payload, most) in ways() {
                assert_eq!(pipe.shutdown(&payload, most), Answer::BrokeOff, "{payload} {part:?}");
            }
            assert_eq!(engine.connections(), 3, "each is asked anew");
        }
        // And one whose snapshot breaks off.
        let engine = served(|mut stream| {
            say(&mut stream, r#"{"v":1,"type":"snap"#);
            None
        });
        assert_eq!(engine.pipe(SOON).shutdown(&json!({"force": true}), None), Answer::Nobody);
        assert_eq!(engine.pipe(SOON).version(SOON), None);
        engine.connections();
    }

    /// A slow engine is not asked a second time, so no more than one thread waits for it.
    #[test]
    fn the_next_question_waits_for_the_answer_that_is_still_out() {
        let (go, wait) = channel::<()>();
        let engine = served(move |mut stream| {
            greet(&mut stream, "0.2.0");
            let (id, ..) = request(&mut stream);
            wait.recv().unwrap();
            say(&mut stream, &format!("{}\n", reply_ok(Some(id), json!({}))));
            Some(stream)
        });
        let pipe = engine.pipe(SOON);
        let payload = json!({"force": false});
        for _ in 0..3 {
            assert_eq!(pipe.shutdown(&payload, Some(SHORT)), Answer::Nobody);
        }
        go.send(()).unwrap();
        assert_eq!(pipe.shutdown(&payload, Some(SOON)), Answer::Done);
        assert_eq!(engine.connections(), 1);
    }

    #[test]
    fn another_question_does_not_get_the_answer_that_is_still_out() {
        let engine = served(|mut stream| {
            greet(&mut stream, "0.2.0");
            let (id, _, payload) = request(&mut stream);
            if payload["force"] == json!(true) {
                say(&mut stream, &format!("{}\n", reply_ok(Some(id), json!({}))));
            }
            Some(stream)
        });
        let pipe = engine.pipe(SOON);
        assert_eq!(pipe.shutdown(&json!({"force": false}), Some(SHORT)), Answer::Nobody);
        assert_eq!(pipe.shutdown(&json!({"force": true}), Some(SOON)), Answer::Done);
        assert_eq!(engine.connections(), 2);
    }

    #[test]
    fn the_version_is_the_snapshots() {
        let engine = served(|mut stream| {
            greet(&mut stream, "0.3.0");
            Some(stream)
        });
        assert_eq!(engine.pipe(SOON).version(SOON), Some("0.3.0".to_string()));
        engine.connections();
    }

    /// Such as one from before the snapshot had it. It can still be stopped.
    #[test]
    fn an_engine_that_does_not_say_its_version_answers_all_the_same() {
        let engine = served(|mut stream| {
            say(&mut stream, "{\"v\":1,\"type\":\"snapshot\",\"id\":null,\"payload\":{\"jobs\":[]}}\n");
            // The client that asks for the version only is gone by then.
            let mut line = String::new();
            if stream.reader.read_line(&mut line).unwrap() > 0 {
                say(&mut stream, &format!("{}\n", reply_ok(Some(1), json!({}))));
            }
            Some(stream)
        });
        let pipe = engine.pipe(SOON);
        assert_eq!(pipe.version(SOON), None);
        assert_eq!(pipe.shutdown(&json!({"force": false}), Some(SOON)), Answer::Done);
        engine.connections();
    }

    #[test]
    fn a_wrong_word_is_an_argument_error() {
        for (argv, error) in [
            (
                &["setup"][..],
                "setup: error: the following arguments are required: check, who, stop, start, undo or forget",
            ),
            (&["setup", "nonsense"], "setup: error: unknown command nonsense"),
            (&["setup", "check", "extra"], "setup check: error: unrecognized arguments: extra"),
            (&["setup", "check", "--installed"], "setup check: error: argument --installed: expected one argument"),
            (
                &["setup", "check", "--remove", "--installed", "1.0.0"],
                "setup check: error: argument --installed: not allowed with --remove",
            ),
            (&["setup", "stop", "extra"], "setup stop: error: unrecognized arguments: extra"),
            (
                &["setup", "stop", "--force", "--wait"],
                "setup stop: error: argument --wait: not allowed with argument --force",
            ),
            (&["setup", "stop", "--watch"], "setup stop: error: argument --watch: expected one argument"),
            (&["setup", "stop", "--watch", "x"], "setup stop: error: argument --watch: invalid int value: 'x'"),
            (&["setup", "start", "extra"], "setup start: error: unrecognized arguments: extra"),
            (&["setup", "start", "--remove"], "setup start: error: unrecognized arguments: --remove"),
            (&["setup", "undo", "all"], "setup undo: error: unrecognized arguments: all"),
            (&["setup", "undo", "--all", "--force"], "setup undo: error: unrecognized arguments: --force"),
        ] {
            for pc in [None, Some(&fresh())] {
                assert_eq!(ctl(argv, pc), (2, String::new(), format!("lazymkvctl {error}\n")), "{argv:?}");
            }
        }
    }

    #[test]
    fn setup_works_on_windows_only() {
        for argv in [
            &["setup", "check"][..],
            &["setup", "check", "--remove"],
            &["setup", "who"],
            &["setup", "stop"],
            &["setup", "start"],
            &["setup", "undo"],
            &["setup", "undo", "--all"],
            &["setup", "forget"],
        ] {
            assert_eq!(ctl(argv, None), (4, String::new(), "lazymkvctl: setup works on Windows only\n".into()));
        }
    }

    #[test]
    fn the_answer_is_one_sentence_and_a_code() {
        let ordinary = FakePc { raised: false, ..fresh() };
        let refused = (1, "Setup needs administrator rights.\n".to_string(), String::new());
        for argv in [&["setup", "check"][..], &["setup", "check", "--remove"]] {
            assert_eq!(ctl(argv, Some(&ordinary)), refused);
        }
        let passed = |sentence: &str| (0, format!("{sentence}\n"), String::new());
        assert_eq!(ctl(&["setup", "check"], Some(&fresh())), passed("lazymkv can be installed."));
        let update = ["setup", "check", "--installed", env!("CARGO_PKG_VERSION")];
        assert_eq!(ctl(&update, Some(&fresh())), passed("lazymkv can be installed."));
        assert_eq!(ctl(&["setup", "check", "--remove"], Some(&fresh())), passed("lazymkv can be removed."));
    }

    /// `--remove` asks for less (TS-R16), so it must reach the other check.
    #[test]
    fn the_check_before_a_removal_is_another_one() {
        let pc = FakePc { data_look: Err("D is a link".into()), ..fresh() };
        let (code, said, _) = ctl(&["setup", "check"], Some(&pc));
        assert_eq!((code, said.lines().count()), (1, 1), "{said}");
        assert!(said.starts_with("lazymkv can't use its data folder. D is a link. "), "{said}");
        assert_eq!(ctl(&["setup", "check", "--remove"], Some(&pc)).0, 0);
    }

    /// Setup's page takes the name from this, since Inno Setup's own function gives the hidden account's (AP-R15).
    #[test]
    fn who_names_the_user_and_never_the_hidden_account() {
        let who = |pc: &FakePc| ctl(&["setup", "who"], Some(pc));
        assert_eq!(who(&fresh().protected()), said(0, "Ada"));
        // It asks for no rights, unlike the check.
        let ordinary = FakePc { raised: false, ..fresh() };
        assert_eq!(who(&ordinary), said(0, "Ada"));
        let unknown = FakePc { user: Err("no token".into()), ..fresh() };
        assert_eq!(who(&unknown), said(1, "Windows did not say which account this is: no token"));
        let mut nameless = fresh();
        nameless.accounts.remove(FakePc::ADA);
        assert_eq!(who(&nameless), said(1, "Windows did not say which account this is: it has no name"));
        // The number of an account that is gone is no name either.
        nameless.accounts.insert(FakePc::ADA.to_string(), AccountName::Gone);
        assert_eq!(who(&nameless), said(1, "Windows did not say which account this is: it has no name"));
        let extra = "lazymkvctl setup who: error: unrecognized arguments: now\n".to_string();
        assert_eq!(ctl(&["setup", "who", "now"], Some(&fresh())), (2, String::new(), extra));
    }

    fn said(code: i32, sentence: &str) -> (i32, String, String) {
        (code, format!("{sentence}\n"), String::new())
    }

    #[test]
    fn stop_says_that_lazymkv_has_stopped_or_why_not() {
        assert_eq!(ctl(&["setup", "stop"], Some(&idle())), said(0, "lazymkv has stopped."));
        let stays = "lazymkv is still open. Close its window, choose \"Close this icon\" in the menu of its icon \
                     beside the clock, then run this again. If that does not help, restart the PC.";
        assert_eq!(ctl(&["setup", "stop", "--force", "--remove"], Some(&runs(APP))), said(1, stays));
    }

    /// Setup waits for this code with a page of its own, so no other failure has it.
    #[test]
    fn a_disc_in_work_has_a_code_of_its_own() {
        let (engine, asked) = answers(|id| error_line(Some(id), "a step runs"));
        let stop = |words: &[&str]| {
            let argv = [&["setup", "stop"], words].concat();
            ctl_over(&argv, Some(&runs(ENGINE_AND_APP)), Arc::new(engine.connector.clone()))
        };
        let update = "lazymkv is working on a disc. It can finish the step it is at, and the update follows by \
                      itself. That can take an hour or more. Nothing is lost.";
        assert_eq!(stop(&[]), said(3, update));
        assert_eq!(stop(&["--remove"]), said(3, &update.replace("the update", "the removal")));
        assert_eq!(stop(&["--wait"]), said(1, "a step runs"));
        assert_eq!(stop(&["--force", "--remove"]), said(1, "a step runs"));
        let payloads: Vec<Value> = asked.lock().unwrap().iter().map(|(_, payload)| payload.clone()).collect();
        let expected = [
            json!({"force": false, "reason": "update"}),
            json!({"force": false}),
            json!({"force": false, "wait": true, "reason": "update"}),
            json!({"force": true}),
        ];
        assert_eq!(payloads, expected);
        engine.connections();
    }

    /// TS-R22.
    #[test]
    fn setup_is_watched_before_the_first_question() {
        let (engine, asked) = answers(|id| error_line(Some(id), "a step runs"));
        let pc = FakePc { others: vec![7], ..runs(ENGINE) };
        let stop = |pid: &str| {
            let argv = ["setup", "stop", "--watch", pid];
            ctl_over(&argv, Some(&pc), Arc::new(engine.connector.clone()))
        };
        assert_eq!(stop("8"), said(1, "Setup has ended."));
        assert!(asked.lock().unwrap().is_empty() && pc.watched.borrow().is_empty());
        assert_eq!(stop("7").0, 3);
        assert_eq!(*pc.watched.borrow(), [7]);
        assert_eq!(engine.connections(), 1);
    }

    /// Only a program that is gone has ended.
    #[test]
    fn setup_that_cannot_be_watched_has_not_ended() {
        let pc = FakePc { others: vec![7], no_watch: Some("access denied".into()), ..runs(ENGINE) };
        let refused = said(1, "lazymkv could not watch Setup: access denied");
        assert_eq!(ctl(&["setup", "stop", "--watch", "7"], Some(&pc)), refused);
    }

    #[test]
    fn start_says_whether_lazymkv_runs() {
        let engine = served(|mut stream| {
            greet(&mut stream, env!("CARGO_PKG_VERSION"));
            Some(stream)
        });
        let runs = ctl_over(&["setup", "start"], Some(&idle().starts(ENGINE)), Arc::new(engine.connector.clone()));
        assert_eq!(runs, said(0, "lazymkv runs."));
        engine.connections();
        let silent = ctl(&["setup", "start"], Some(&idle().starts(ENGINE)));
        assert_eq!(silent, said(0, "lazymkv is still starting."));
        let pc = FakePc { start: Err("no such task".into()), ..idle() };
        let failed = "lazymkv is installed, but it did not start. Windows did not start its task: no such task";
        assert_eq!(ctl(&["setup", "start"], Some(&pc)), said(1, failed));
    }

    /// The uninstaller shows the lines as they are.
    #[test]
    fn undo_says_that_nothing_is_left_or_what() {
        let nothing = said(0, "What was to be deleted is gone.");
        assert_eq!(ctl(&["setup", "undo"], Some(&idle())), nothing);
        let pc = idle();
        assert_eq!(ctl(&["setup", "undo", "--all"], Some(&pc)), nothing);
        assert!(pc.passwords_forgotten(), "`--all` reaches `undo`");
        let pc = FakePc { user_codes: vec![Ok(Some(16)), Ok(Some(18))], ..idle() };
        let (code, out, err) = ctl(&["setup", "undo", "--all"], Some(&pc));
        assert_eq!((code, err.as_str()), (1, ""));
        let begins: Vec<&str> = out.lines().filter_map(|line| line.split_once(": ")).map(|(begin, _)| begin).collect();
        assert_eq!(begins, ["What agent mode set up is still there", "The logs of agent mode are still there"]);
        assert!(out.ends_with(".\n"), "{out}");
        assert_eq!(ctl(&["setup", "undo"], Some(&runs(APP))), said(1, "lazymkv still runs, so nothing was deleted."));
    }

    /// A removal starts this as the user, so it asks for no rights (AP-R9).
    #[test]
    fn forget_says_what_became_of_the_passwords() {
        let forget = |passwords| {
            let pc = FakePc { raised: false, passwords, ..fresh() };
            let answer = ctl(&["setup", "forget"], Some(&pc));
            assert!(pc.passwords_forgotten() && pc.started().is_empty());
            answer
        };
        assert_eq!(forget(Ok(())), said(0, "The stored passwords are gone."));
        let stay = said(1, "The stored passwords are still there: Windows' error 5");
        assert_eq!(forget(Err("Windows' error 5".into())), stay);
        let extra = "lazymkvctl setup forget: error: unrecognized arguments: now\n".to_string();
        assert_eq!(ctl(&["setup", "forget", "now"], Some(&fresh())), (2, String::new(), extra));
    }
}
