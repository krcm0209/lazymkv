//! lazymkvctl's engine commands (design part 9.6) and the relay of plan, decide and retune's engine forms as the
//! `command` request (design part 9.5). A run checks its words, reads its settings file or its standard input, then
//! opens one connection through the `IpcConnector`, sends at most one request with id 1 and reads the engine's lines
//! until its answer (Rulings T28-a to T28-j).

use std::io::{BufRead, Read, Write};

use lazymkv_core::check_text::check_text;
use lazymkv_core::ipc::{
    read_reply, ChannelResult, Delivery, Envelope, OutputStream, Reply, SelfTest, SelfTestCheck, StartRefused,
    MAX_LINE_BYTES, PROTOCOL_VERSION,
};
use lazymkv_core::lookup::stale::civil_date;
use lazymkv_core::review_doc::{day_month, shown_text};
use lazymkv_core::score::{Row, Score};
use lazymkv_core::settings::SettingsProblem;
use lazymkv_dev::evidence::Ctx;
use lazymkv_dev::pyjson::{dumps, Style};
use lazymkv_dev::Args;
use lazymkv_platform::{ConnectError, IpcConnector, IpcStream};
use serde_json::{json, Value};

use crate::{argument_error, relayed_paths, retune_spec, Env, NOT_ELEVATED, NOT_RUNNING, NO_TRANSPORT, REFUSED};

/// Design part 9.6's engine commands as (name, synopsis after "usage: lazymkvctl "), in its table order.
/// Def: T28. Use: T28.
pub(crate) const ENGINE_COMMANDS: [(&str, &str); 20] = [
    ("status", "status"), ("watch", "watch"), ("history", "history [--before JOB]"),
    ("settings", "settings get | settings set FILE"),
    ("secret", "secret set NAME | secret unset NAME | secret stored NAME"),
    ("check-value", "check-value NAME [--json]"), ("make-folder", "make-folder PATH"),
    ("selftest", "selftest [--plain] [NAME ...]"),
    ("retry", "retry JOB"), ("cancel", "cancel JOB"), ("rip-again", "rip-again JOB"), ("approve", "approve JOB"),
    ("stop", "stop [--force | --wait] [--for restart|update]"),
    ("review", "review JOB [--all] [--json] [--answer ID=WORD ...] [--yes]"),
    ("discard", "discard JOB [--yes] [--remember \"KIND ID\"]"),
    ("sessions", "sessions | sessions close ID | sessions forget ID"),
    ("folders", "folders | folders forget ID"),
    ("score", "score | score --json"),
    ("keep", "keep [--json] | keep ask [--all] | keep set \"KEY=VALUE\" ... (\"KEY=\" opens the question again)"),
    ("test-message", "test-message"),
];

/// The argument error of a request whose line, newline excluded, is longer than MAX_LINE_BYTES (engine.md "Pull
/// request 4"; Ruling T4-R18): checked before any connection, so `settings set` and `secret set` exit 2 with this
/// text where the engine would have closed the connection (exit 4). Def: T4-14. Use: T4-14.
pub(crate) const REQUEST_TOO_LONG: &str = "the request is longer than 4 MiB, the most the engine reads in one line";
/// The message of exit 4 when the connection closes before the answer (T28-d).
pub(crate) const CLOSED: &str = "lazymkvctl: the engine closed the connection before replying";
/// What `stop --wait` says on standard error before it asks: the answer can take as long as a rip (WR-R20). Def: the
/// installer's watcher, task 6. Use: the same.
const STOP_WAITS: &str = "lazymkvctl: lazymkv stops as soon as no step runs, which can take an hour or more. To take \
                          this back, end this command.";
/// The message of exit 1 when `selftest`'s `ok` came with no `selftest_result` push before it (T28-i).
const NO_SELFTEST: &str = "lazymkvctl: the engine replied without a self-test result";
/// The message of exit 4 when `selftest --plain` cannot read the self-test it got.
const BAD_SELFTEST: &str = "lazymkvctl: the engine's reply is not a self-test result";
/// The message of exit 4 when a relayed command's `ok` carries no integer `exit_code`.
const NO_EXIT_CODE: &str = "lazymkvctl: the engine's reply has no exit_code";
/// The message of exit 4 when a `command_output` push of the request lacks a known `stream` or a `line`.
const BAD_OUTPUT: &str = "lazymkvctl: the engine's command_output has no stream and line";
/// The message of exit 4 when `score`'s `ok` carries no counts.
const NO_SCORE: &str = "lazymkvctl: the engine's reply is not a score";
/// The message of exit 4 when `folders`' `ok` carries no rows of folders.
const NO_FOLDERS: &str = "lazymkvctl: the engine's reply is not a list of folders";
/// The argument error of `check-value` with a word too many, which can be the value.
const NO_VALUE_WORD: &str = "it takes one NAME, and reads the value from standard input";
/// The message of exit 4 when `check-value`'s or `make-folder`'s `ok` carries no check.
const NO_CHECK: &str = "lazymkvctl: the engine's reply is not a check";
/// The message of exit 4 when `test-message`'s `ok` carries no channels.
const NO_CHANNELS: &str = "lazymkvctl: the engine's reply names no channels";

/// Runs one engine command of design part 9.6; argv[0] is an ENGINE_COMMANDS name. Exits 0 on `ok`, 1 on `error`,
/// 2 on an argument error, 4 when no engine answered (T28-d); `test-message` also exits 1 when its message did not
/// arrive (`sent`), and `check-value` and `make-folder` when their check did not pass. Def: T28. Use: T28.
pub(crate) fn run(argv: &[String], env: Env) -> i32 {
    let name = argv[0].as_str();
    match exchange_of(name, &argv[1..], env.ctx, &mut *env.stdin).and_then(within_line_limit) {
        Ok(exchange) => talk(env, exchange),
        Err(message) => {
            let synopsis = ENGINE_COMMANDS.iter().find(|(command, _)| *command == name).map_or(name, |(_, text)| text);
            let _ = writeln!(env.err, "usage: lazymkvctl {synopsis}");
            argument_error(env.err, name, &message)
        }
    }
}

/// Sends the engine form of `plan --job`, `decide --job --title` or `retune --jobs` as `command` (design part 9.5),
/// prints the relayed lines and exits with the child's code; an `error` reply exits 2 (RP24). The child runs in the
/// engine's working folder, so a relayed plan's or decide's path flag whose value is relative is sent again, made
/// absolute against lazymkvctl's own (`relayed_paths`, V10's ruling), as retune's `--spec` is (K7), and retune's
/// `--snapshot`, `--compare`, `--text` and each `--evidence` half too (call 13); the `--spec` pair goes at the first
/// `--`, else at the end, as `relayed_paths` places its added words. Def: T28. Use: T28, T5-22.
pub(crate) fn relay(argv: &[String], env: Env) -> i32 {
    let mut words = relayed_paths(env.ctx, argv);
    if argv[0] == "retune" {
        match retune_spec(env.ctx, &argv[1..]) {
            Ok(spec) => {
                let at = words.iter().position(|word| word == "--").unwrap_or(words.len());
                words.splice(at..at, ["--spec".to_string(), spec.to_string_lossy().into_owned()]);
            }
            Err(message) => return argument_error(env.err, "retune", &message),
        }
    }
    match within_line_limit(Exchange::ask("command", json!({ "words": words }), Answer::ExitCode)) {
        Ok(exchange) => talk(env, exchange),
        Err(message) => argument_error(env.err, &argv[0], &message),
    }
}

/// The line `talk` sends for a request, newline excluded: the envelope of `kind` and `payload` with id 1 (T28-c). It
/// is built once, when the exchange is made, so the payload is moved in and the text is held once (PR #15 review
/// round 1, R8).
fn request_line(kind: &str, payload: Value) -> String {
    let envelope = Envelope { v: PROTOCOL_VERSION, kind: kind.to_string(), id: Some(1), payload };
    serde_json::to_string(&envelope).expect("an envelope of JSON values serialises")
}

/// `exchange` unchanged, or Err(REQUEST_TOO_LONG) when its request line is longer than MAX_LINE_BYTES bytes; an
/// exchange that sends nothing passes.
fn within_line_limit(exchange: Exchange) -> Result<Exchange, String> {
    match &exchange.request {
        Some(line) if line.len() > MAX_LINE_BYTES => Err(REQUEST_TOO_LONG.to_string()),
        _ => Ok(exchange),
    }
}

/// What one exchange sends and waits for.
struct Exchange {
    /// The request's line, newline excluded, serialised once and sent as it is measured (T28-c); None sends nothing.
    request: Option<String>,
    /// What ends the exchange.
    wait: Wait,
    /// A line for standard error, written once an engine answers the connection and before the request goes out.
    says: Option<&'static str>,
}

impl Exchange {
    /// An exchange that sends `kind` with `payload` and waits for its reply.
    fn ask(kind: &'static str, payload: Value, answer: Answer) -> Exchange {
        Exchange { request: Some(request_line(kind, payload)), wait: Wait::Reply(answer), says: None }
    }

    /// An exchange that sends nothing and waits for `wait`.
    fn listen(wait: Wait) -> Exchange {
        Exchange { request: None, wait, says: None }
    }
}

/// What ends an exchange.
enum Wait {
    /// The first `snapshot` push, whose payload is printed, or with Some(key) that key of it (status, settings get;
    /// T28-a); a missing key prints `null`.
    Snapshot(Option<&'static str>),
    /// The connection's close; every line is printed as received (watch, T28-b).
    Close,
    /// The `ok` or `error` reply to request 1.
    Reply(Answer),
}

/// What an `ok` reply prints and the exit code it gives.
enum Answer {
    /// Nothing; exit 0.
    Nothing,
    /// The reply's `result` (history, T28-a); exit 0.
    Result,
    /// The last `selftest_result` push's payload, exit 0; without one NO_SELFTEST, exit 1 (T28-i). With `names` only
    /// these rows of it, also from an engine that checks them all, and one stderr line for each that the engine did not
    /// send; with `plain` a sentence for each row (EP-R25).
    Selftest { names: Vec<String>, plain: bool },
    /// The relayed command's `exit_code`; an `error` reply exits 2 instead of 1 (RP24).
    ExitCode,
    /// The reply's `result` in words (`score_text`); exit 0, or NO_SCORE and exit 4.
    Score,
    /// The reply's `result` in words (`folders_text`); exit 0, or NO_FOLDERS and exit 4.
    Folders,
    /// That the folder is forgotten; exit 0.
    Forgotten,
    /// The reply's `channels`, one line each (`sent`); exit 0 or 1, or NO_CHANNELS and exit 4.
    TestMessage,
    /// The reply's row, as its sentence (`check_text`) or, with `json`, as it came; exit 0 when it passed, else 1, or
    /// NO_CHECK and exit 4.
    Check { json: bool },
}

/// The checked exchange of engine command `name` over `words` (design part 9.6's table). Every check, the settings
/// file read and the standard-input read happen here, before any connection (T28-h), and so does the line's length
/// too (Ruling T4-R18); Err is the argument error's text.
fn exchange_of(name: &str, words: &[String], ctx: &Ctx, stdin: &mut dyn Read) -> Result<Exchange, String> {
    let job_request = |kind: &'static str| -> Result<Exchange, String> {
        let job = one_word(words, "JOB")?;
        Ok(Exchange::ask(kind, json!({ "job": job }), Answer::Nothing))
    };
    match name {
        "status" => {
            nothing_left(Args::new(words, &[]))?;
            Ok(Exchange::listen(Wait::Snapshot(None)))
        }
        "watch" => {
            nothing_left(Args::new(words, &[]))?;
            Ok(Exchange::listen(Wait::Close))
        }
        "history" => {
            let mut args = Args::new(words, &["--before"]);
            let before = args.flag("--before")?;
            nothing_left(args)?;
            Ok(Exchange::ask("history", json!({ "before": before }), Answer::Result))
        }
        "settings" => settings(words, ctx),
        "secret" => secret(words, stdin),
        "check-value" => check_value(words, stdin),
        "make-folder" => {
            let path = one_word(words, "PATH")?;
            Ok(Exchange::ask("make_folder", json!({ "path": path }), Answer::Check { json: false }))
        }
        "selftest" => {
            let mut args = Args::new(words, &["--plain"]);
            let plain = args.switch("--plain");
            let names = args.positionals()?;
            let payload = if names.is_empty() { Value::Null } else { json!({ "names": names }) };
            Ok(Exchange::ask("run_selftest", payload, Answer::Selftest { names, plain }))
        }
        "retry" => job_request("retry"),
        "cancel" => job_request("cancel"),
        "rip-again" => job_request("rip_again"),
        "approve" => {
            let job = one_word(words, "JOB")?;
            Ok(Exchange::ask("review_action", json!({ "job": job, "action": "approve" }), Answer::Nothing))
        }
        "stop" => {
            let mut args = Args::new(words, &["--force", "--wait", "--for"]);
            let force = args.switch("--force");
            let wait = args.switch("--wait");
            let reason = args.flag("--for")?;
            nothing_left(args)?;
            if force && wait {
                return Err("argument --wait: not allowed with argument --force".to_string());
            }
            // The key goes out only with `--wait`, so a plain stop's line stays as older engines got it.
            let mut payload = json!({ "force": force });
            if wait {
                payload["wait"] = json!(true);
            }
            match reason.as_deref() {
                None => {}
                Some(reason @ ("restart" | "update")) => payload["reason"] = json!(reason),
                Some(other) => {
                    return Err(format!("argument --for: invalid choice: '{other}' (choose from 'restart', 'update')"));
                }
            }
            let says = wait.then_some(STOP_WAITS);
            Ok(Exchange { says, ..Exchange::ask("shutdown", payload, Answer::Nothing) })
        }
        "sessions" => sessions(words),
        "folders" => folders(words),
        "score" => {
            let mut args = Args::new(words, &["--json"]);
            let answer = if args.switch("--json") { Answer::Result } else { Answer::Score };
            nothing_left(args)?;
            Ok(Exchange::ask("score", Value::Null, answer))
        }
        "test-message" => {
            nothing_left(Args::new(words, &[]))?;
            Ok(Exchange::ask("test_message", Value::Null, Answer::TestMessage))
        }
        _ => Err(format!("{name} is not an engine command")),
    }
}

/// Err("unrecognized arguments: ...") when `args` holds any word no call took, as argparse words it.
fn nothing_left(args: Args) -> Result<(), String> {
    unrecognized(&args.positionals()?)
}

/// Err("unrecognized arguments: ...") naming `left`, or Ok when it is empty.
pub(crate) fn unrecognized(left: &[String]) -> Result<(), String> {
    if left.is_empty() {
        Ok(())
    } else {
        Err(format!("unrecognized arguments: {}", left.join(" ")))
    }
}

/// The one word that is all a command takes, called `what` in its usage: the JOB of `retry`, `cancel`, `rip-again` and
/// `approve`, and the PATH of `make-folder`.
fn one_word(words: &[String], what: &str) -> Result<String, String> {
    let mut left = Args::new(words, &[]).positionals()?;
    if left.is_empty() {
        return Err(format!("the following arguments are required: {what}"));
    }
    let word = left.remove(0);
    unrecognized(&left)?;
    Ok(word)
}

/// `sessions` asks for the stored season sessions and prints the rows as `history` does. `sessions close ID` and
/// `sessions forget ID` send `session_action` and print nothing (phase 4 design, part 12; Z4-17). The action is checked
/// here, so a word other than `close` or `forget` never reaches the engine (sentence 10).
fn sessions(words: &[String]) -> Result<Exchange, String> {
    let words = Args::new(words, &[]).positionals()?;
    let Some((action, rest)) = words.split_first() else {
        return Ok(Exchange::ask("sessions", Value::Null, Answer::Result));
    };
    if action != "close" && action != "forget" {
        return Err(format!("invalid choice: '{action}' (choose from 'close', 'forget')"));
    }
    let (id, rest) = rest.split_first().ok_or("the following arguments are required: ID")?;
    unrecognized(rest)?;
    Ok(Exchange::ask("session_action", json!({ "id": id, "action": action }), Answer::Nothing))
}

/// `folders` asks for the remembered library folders and says where the next disc of each film and show goes, and
/// `folders forget ID` drops one entry (LF-R14, sentence 7). The action is checked here, as `sessions`' is.
fn folders(words: &[String]) -> Result<Exchange, String> {
    let words = Args::new(words, &[]).positionals()?;
    let Some((action, rest)) = words.split_first() else {
        return Ok(Exchange::ask("folders", Value::Null, Answer::Folders));
    };
    if action != "forget" {
        return Err(format!("invalid choice: '{action}' (choose from 'forget')"));
    }
    let (id, rest) = rest.split_first().ok_or("the following arguments are required: ID")?;
    unrecognized(rest)?;
    Ok(Exchange::ask("folder_action", json!({ "id": id, "action": action }), Answer::Forgotten))
}

/// `settings get` waits for the snapshot's `settings`; `settings set FILE` sends FILE's object as `settings_set`.
fn settings(words: &[String], ctx: &Ctx) -> Result<Exchange, String> {
    let words = Args::new(words, &[]).positionals()?;
    match words.split_first() {
        None => Err("the following arguments are required: get or set".to_string()),
        Some((action, rest)) if action == "get" => {
            unrecognized(rest)?;
            Ok(Exchange::listen(Wait::Snapshot(Some("settings"))))
        }
        Some((action, rest)) if action == "set" => {
            let (file, rest) = rest.split_first().ok_or("the following arguments are required: FILE")?;
            unrecognized(rest)?;
            Ok(Exchange::ask("settings_set", settings_file(ctx, file)?, Answer::Nothing))
        }
        Some((action, _)) => Err(format!("invalid choice: '{action}' (choose from 'get', 'set')")),
    }
}

/// The JSON object in `file` (taken against the working folder); Err "<FILE>: <io error>" or "<FILE>: not a JSON
/// object".
fn settings_file(ctx: &Ctx, file: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(ctx.abs(file)).map_err(|error| format!("{file}: {error}"))?;
    match serde_json::from_str::<Value>(&text) {
        Ok(object @ Value::Object(_)) => Ok(object),
        _ => Err(format!("{file}: not a JSON object")),
    }
}

/// `secret unset NAME` sends NAME as `secret_unset`, and `secret stored NAME` as `secret_stored`; neither reads
/// standard input. `secret set NAME` sends NAME and standard input's value (T28-f) as `secret_set`. The owner types
/// `tmdb_token` (the TMDb token the lookups and the self-test's token check send, design part 8.1) and the two webhook
/// URLs this way only, never as an argument, at the elevated console (design part 9.6, A6); the value is never printed,
/// and a refusal never holds it.
fn secret(words: &[String], stdin: &mut dyn Read) -> Result<Exchange, String> {
    let words = Args::new(words, &[]).positionals()?;
    let name = match words.split_first() {
        None => return Err("the following arguments are required: set, unset or stored".to_string()),
        Some((action, rest)) if ["set", "unset", "stored"].contains(&action.as_str()) => {
            let (name, rest) = rest.split_first().ok_or("the following arguments are required: NAME")?;
            unrecognized(rest)?;
            let named = |kind: &'static str| Ok(Exchange::ask(kind, json!({ "name": name }), Answer::Nothing));
            match action.as_str() {
                "unset" => return named("secret_unset"),
                "stored" => return named("secret_stored"),
                _ => name,
            }
        }
        Some((action, _)) => {
            return Err(format!("invalid choice: '{action}' (choose from 'set', 'unset', 'stored')"));
        }
    };
    let value = stdin_value(stdin)?;
    Ok(Exchange::ask("secret_set", json!({ "name": name, "value": value }), Answer::Nothing))
}

/// `check-value NAME` sends NAME and standard input's value, read as `secret set` reads it, as `check_value`: the
/// engine tries the value and saves nothing. A value given as a word is refused with NO_VALUE_WORD, which does not hold
/// it. Def: the desktop app's engine part, task 12.
fn check_value(words: &[String], stdin: &mut dyn Read) -> Result<Exchange, String> {
    let mut args = Args::new(words, &["--json"]);
    let json = args.switch("--json");
    let left = args.positionals().map_err(|_| NO_VALUE_WORD)?;
    let name = match left.as_slice() {
        [] => return Err("the following arguments are required: NAME".to_string()),
        [name] => name,
        _ => return Err(NO_VALUE_WORD.to_string()),
    };
    let value = stdin_value(stdin)?;
    Ok(Exchange::ask("check_value", json!({ "name": name, "value": value }), Answer::Check { json }))
}

/// The whole of standard input with one trailing "\n" or "\r\n" removed (T28-f); Err when it cannot be read as text
/// or the value is empty.
fn stdin_value(stdin: &mut dyn Read) -> Result<String, String> {
    let mut text = String::new();
    stdin.read_to_string(&mut text).map_err(|error| format!("standard input: {error}"))?;
    let value = text.strip_suffix("\r\n").or_else(|| text.strip_suffix('\n')).unwrap_or(&text);
    if value.is_empty() {
        return Err("no value on standard input".to_string());
    }
    Ok(value.to_string())
}

/// The connection to the engine, or the message of exit 4 when there is none. When no engine runs and the last start
/// left its reason, a second line of the message gives it.
pub(crate) fn open(connector: Option<&dyn IpcConnector>) -> Result<IpcStream, String> {
    let connector = connector.ok_or(NO_TRANSPORT)?;
    connector.connect().map_err(|error| match error {
        ConnectError::NotRunning => match connector.last_refusal() {
            Some(refused) => format!("{NOT_RUNNING}\n{}", refusal_line(&refused)),
            None => NOT_RUNNING.to_string(),
        },
        ConnectError::Refused => REFUSED.to_string(),
        ConnectError::NotElevated => NOT_ELEVATED.to_string(),
        ConnectError::NoTransport => NO_TRANSPORT.to_string(),
    })
}

/// When the last start was refused, by which version and why. The time is shown in UTC, to the minute.
fn refusal_line(refused: &StartRefused) -> String {
    let StartRefused { time, version, message } = refused;
    let (year, month, day) = civil_date(*time);
    let (hour, minute) = (time / 3600 % 24, time / 60 % 60);
    format!(
        "The last start was refused ({year:04}-{month:02}-{day:02} {hour:02}:{minute:02} UTC, lazymkv {version}): \
         {message}"
    )
}

/// Opens one connection, sends the exchange's request with id 1 (T28-c), then reads the engine's lines until the
/// exchange's wait is met, and returns the exit code. The exchange's `says` line, if there is one, goes to standard
/// error after the connection is open and before the request is sent. Each line goes through `read_reply`:
/// - a `command_output` push of request 1 writes its line to `out` or `err`, chosen by its stream;
/// - a `selftest_result` push is kept for `Answer::Selftest`;
/// - a `snapshot` push ends `Wait::Snapshot`;
/// - the `ok` or `error` of request 1 ends `Wait::Reply`;
/// - anything else is skipped, except under `Wait::Close`, where every line is printed as received.
///
/// The connection's close exits 0 under `Wait::Close` and 4 with CLOSED otherwise; a line that cannot be read or that
/// `read_reply` refuses exits 4 (T28-d).
fn talk(env: Env, exchange: Exchange) -> i32 {
    let Exchange { request, wait, says } = exchange;
    let IpcStream { mut reader, mut writer } = match open(env.connector) {
        Ok(stream) => stream,
        Err(message) => {
            let _ = writeln!(env.err, "{message}");
            return 4;
        }
    };
    if let Some(said) = says {
        let _ = writeln!(env.err, "{said}");
    }
    if let Some(line) = request {
        let sent = writer.write_all(line.as_bytes()).and_then(|()| writer.write_all(b"\n")).and_then(|()| writer.flush());
        if sent.is_err() {
            let _ = writeln!(env.err, "{CLOSED}");
            return 4;
        }
    }
    let mut selftest = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) if matches!(wait, Wait::Close) => return 0,
            Ok(0) => {
                let _ = writeln!(env.err, "{CLOSED}");
                return 4;
            }
            Ok(_) => {}
            Err(error) => {
                let _ = writeln!(env.err, "lazymkvctl: {error}");
                return 4;
            }
        }
        let reply = match read_reply(line.trim_end()) {
            Ok(reply) => reply,
            Err(message) => {
                let _ = writeln!(env.err, "lazymkvctl: {message}");
                return 4;
            }
        };
        match (reply, &wait) {
            (_, Wait::Close) => {
                let text = match line.strip_suffix('\n') {
                    Some(text) => text.strip_suffix('\r').unwrap_or(text),
                    None => &line,
                };
                // A standard output nobody reads any more ends the watch rather than leaving it running unseen.
                if writeln!(env.out, "{text}").and_then(|()| env.out.flush()).is_err() {
                    return 1;
                }
            }
            (Reply::Push(envelope), Wait::Snapshot(key)) if envelope.kind == "snapshot" => {
                let value = match key {
                    Some(key) => envelope.payload.get(*key).cloned().unwrap_or(Value::Null),
                    None => envelope.payload,
                };
                print_json(env.out, &value);
                return 0;
            }
            (Reply::Push(envelope), _) if envelope.kind == "selftest_result" => selftest = Some(envelope.payload),
            (Reply::Push(envelope), _) if envelope.kind == "command_output" && envelope.id == Some(1) => {
                let stream = envelope.payload.get("stream").cloned().map(serde_json::from_value::<OutputStream>);
                let text = envelope.payload.get("line").and_then(Value::as_str);
                let _ = match (stream, text) {
                    (Some(Ok(OutputStream::Stdout)), Some(text)) => writeln!(env.out, "{text}"),
                    (Some(Ok(OutputStream::Stderr)), Some(text)) => writeln!(env.err, "{text}"),
                    _ => {
                        let _ = writeln!(env.err, "{BAD_OUTPUT}");
                        return 4;
                    }
                };
            }
            (Reply::Ok { id: Some(1), result }, Wait::Reply(answer)) => {
                return answered(answer, result, selftest, env.out, env.err);
            }
            (Reply::Error { id: Some(1), message, problems, .. }, Wait::Reply(answer)) => {
                print_refusal(env.err, &message, &problems);
                return if matches!(answer, Answer::ExitCode) { 2 } else { 1 };
            }
            _ => {}
        }
    }
}

/// What an `ok` of request 1 prints, and its exit code.
fn answered(answer: &Answer, result: Value, selftest: Option<Value>, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match answer {
        Answer::Nothing => 0,
        Answer::Result => {
            print_json(out, &result);
            0
        }
        Answer::Selftest { names, plain } => match selftest {
            Some(mut payload) => {
                if let Some(rows) = payload.get_mut("checks").and_then(Value::as_array_mut) {
                    rows.retain(|row| names.is_empty() || names.iter().any(|name| row["name"] == name.as_str()));
                    for (at, name) in names.iter().enumerate() {
                        let sent = rows.iter().any(|row| row["name"] == name.as_str());
                        if !sent && !names[..at].contains(name) {
                            let _ = writeln!(err, "lazymkvctl: the engine sent no row \"{name}\"");
                        }
                    }
                }
                if *plain {
                    return selftest_text(payload, out, err);
                }
                print_json(out, &payload);
                0
            }
            None => {
                let _ = writeln!(err, "{NO_SELFTEST}");
                1
            }
        },
        Answer::ExitCode => match result.get("exit_code").and_then(Value::as_i64).map(i32::try_from) {
            Some(Ok(code)) => code,
            _ => {
                let _ = writeln!(err, "{NO_EXIT_CODE}");
                4
            }
        },
        Answer::Score => match serde_json::from_value::<Score>(result) {
            Ok(score) => {
                let _ = write!(out, "{}", score_text(&score));
                0
            }
            Err(_) => {
                let _ = writeln!(err, "{NO_SCORE}");
                4
            }
        },
        Answer::Folders => match folders_text(&result) {
            Some(text) => {
                let _ = write!(out, "{text}");
                0
            }
            None => {
                let _ = writeln!(err, "{NO_FOLDERS}");
                4
            }
        },
        Answer::Forgotten => {
            let _ = writeln!(out, "Forgotten. The next disc of it is looked up again.");
            0
        }
        Answer::TestMessage => match result.get("channels").cloned().map(serde_json::from_value::<Vec<ChannelResult>>) {
            Some(Ok(channels)) => sent(&channels, out),
            _ => {
                let _ = writeln!(err, "{NO_CHANNELS}");
                4
            }
        },
        Answer::Check { json } => match serde_json::from_value::<SelfTestCheck>(result.clone()) {
            Ok(row) => {
                if *json {
                    print_json(out, &result);
                } else {
                    let _ = writeln!(out, "{}", check_text(&row));
                }
                i32::from(!row.ok)
            }
            Err(_) => {
                let _ = writeln!(err, "{NO_CHECK}");
                4
            }
        },
    }
}

/// The rows of `folders` in words, a line for each, in the engine's order (sentence 7). A row without a folder is a
/// film or show that goes into the namer's own. None when `rows` is no such list.
fn folders_text(rows: &Value) -> Option<String> {
    let line = |row: &Value| {
        let text = |key: &str| row.get(key)?.as_str().map(shown_text);
        let folder = match row.get("folder")? {
            Value::Null => "a folder of its own".to_string(),
            _ => text("folder")?,
        };
        Some(format!("{}  {}  goes into  {folder}\n", text("id")?, text("title")?))
    };
    let lines: String = rows.as_array()?.iter().map(line).collect::<Option<_>>()?;
    let nothing = "No folder is remembered for the library folders set now.\n";
    Some(if lines.is_empty() { nothing.to_string() } else { lines })
}

/// `selftest --plain`: `<name>: <sentence>` for each row, in the words of the desktop app (`check_text`). Exit 0, also
/// when a row failed; BAD_SELFTEST and exit 4 for a `payload` that is no self-test.
fn selftest_text(payload: Value, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Ok(selftest) = serde_json::from_value::<SelfTest>(payload) else {
        let _ = writeln!(err, "{BAD_SELFTEST}");
        return 4;
    };
    for row in &selftest.checks {
        let _ = writeln!(out, "{}: {}", row.name, check_text(row));
    }
    0
}

/// `test-message` in words (PU-3): one line per channel, how to switch on one that is off, and with none set how to set
/// one. Exit 0 when the message arrived at one channel at least and at every one that is set and on, else 1.
fn sent(channels: &[ChannelResult], out: &mut dyn Write) -> i32 {
    let (mut delivered, mut failed) = (0, 0);
    for channel in channels {
        let (name, switch) = match channel.name.as_str() {
            "ha_webhook_url" => ("Home Assistant", "home_assistant"),
            "webhook_url" => ("webhook", "webhook"),
            other => (other, other),
        };
        let line = match &channel.result {
            Delivery::Delivered => {
                delivered += 1;
                format!("{name}: delivered.")
            }
            Delivery::NotSet => format!("{name}: not set up."),
            Delivery::Off => {
                format!("{name}: switched off. To switch it on, set messages.{switch} to true in the settings.")
            }
            Delivery::Failed { reason } => {
                failed += 1;
                format!("{name}: not delivered. Details: {reason}")
            }
        };
        let _ = writeln!(out, "{line}");
    }
    if channels.iter().all(|channel| channel.result == Delivery::NotSet) {
        let _ = writeln!(out, "To set one up: lazymkvctl secret set ha_webhook_url");
    }
    i32::from(delivered == 0 || failed > 0)
}

/// `score` in words (PU-7, design 16.1): the filed discs by row, why lazymkv asked, the discs not filed and those left
/// out. The day is the sheet's (`day_month`) with its year, in UTC. The labels and the numbers of the rows and reasons
/// share their columns: the reasons are padded to the rows' labels, or to the longest reason when that is longer, and
/// the numbers grow with the largest one.
fn score_text(score: &Score) -> String {
    const LABEL: usize = "without a question".len();
    let rows: [(&str, Row); 3] = [
        ("without a question", score.without_question),
        ("after a question", score.after_question),
        ("after a failure", score.after_failure),
    ];
    let digits = |numbers: &[u32]| numbers.iter().map(|number| number.to_string().len()).max().unwrap_or_default();
    let discs = rows.map(|(_, row)| row.discs);
    let reason_discs: Vec<u32> = score.reasons.iter().map(|&(_, discs)| discs).collect();
    let count = digits(&discs).max(digits(&reason_discs));
    let corrected = digits(&rows.map(|(_, row)| row.corrected));
    let again = digits(&rows.map(|(_, row)| row.ripped_again));
    let mut lines = Vec::new();
    match score.since_unix {
        Some(since) => {
            let (year, _, _) = civil_date(since);
            let total: u32 = discs.iter().sum();
            lines.push(format!("Discs filed since {} {year}: {total}", day_month(since)));
            lines.extend(rows.iter().map(|(label, row)| {
                format!(
                    "  {label:LABEL$}    {:>count$}    {:>corrected$} corrected later, {:>again$} ripped again",
                    row.discs, row.corrected, row.ripped_again
                )
            }));
        }
        // Discs that were left out may have been filed, so then only the counted ones are spoken of.
        None => {
            let none = if score.gaps == 0 && score.elsewhere == 0 {
                "No disc has been filed into these library folders yet."
            } else {
                "None of the discs counted here has been filed yet."
            };
            lines.push(none.to_string());
        }
    }
    if !score.reasons.is_empty() {
        lines.push(String::new());
        lines.push("Why lazymkv asked (one disc can have several reasons):".to_string());
        let longest = score.reasons.iter().map(|(reason, _)| reason.as_str().len()).fold(LABEL, usize::max);
        lines.extend(score.reasons.iter().map(|(reason, discs)| {
            format!("  {:longest$}    {discs:>count$}", reason.as_str())
        }));
    }
    lines.push(String::new());
    let wait = if score.waiting == 1 { "waits" } else { "wait" };
    lines.push(format!(
        "Not filed: {} {wait} for your answer, {} failed, {} at work, {} discarded",
        score.waiting, score.failed, score.at_work, score.discarded
    ));
    lines.push(format!(
        "Left out: {} with a gap in their history, {} first ripped for other library folders",
        score.gaps, score.elsewhere
    ));
    lines.push("A file you rename, move or replace by hand is not counted: lazymkv does not see it.".to_string());
    lines.push("These counts stay on this computer.".to_string());
    lines.join("\n") + "\n"
}

/// An `error` reply as T28-e prints it: `lazymkvctl: <message>`, then `lazymkvctl: <key>: <problem>` per problem.
pub(crate) fn print_refusal(err: &mut dyn Write, message: &str, problems: &[SettingsProblem]) {
    let _ = writeln!(err, "lazymkvctl: {message}");
    for problem in problems {
        print_problem(err, problem);
    }
}

/// One settings problem: `lazymkvctl: <key>: <problem>`.
pub(crate) fn print_problem(err: &mut dyn Write, problem: &SettingsProblem) {
    let _ = writeln!(err, "lazymkvctl: {}: {}", problem.key, problem.problem);
}

/// `value` in lazymkvctl's one JSON style, indent 1 and ASCII, and a newline (T28-a).
pub(crate) fn print_json(out: &mut dyn Write, value: &Value) {
    let _ = writeln!(out, "{}", dumps(value, Style::INDENT1_ASCII));
}

#[cfg(test)]
mod tests {
    use super::{Answer, Exchange, REQUEST_TOO_LONG};
    use crate::{run, Env, NOT_ELEVATED, NOT_RUNNING, NO_TRANSPORT, REFUSED};
    use lazymkv_core::ipc::{
        error_line, push_line, reply_error, reply_ok, OutputStream, Push, StartRefused, MAX_LINE_BYTES,
    };
    use lazymkv_core::review::ReviewReason;
    use lazymkv_core::score::{Row, Score};
    use lazymkv_core::settings::SettingsProblem;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_dev::evidence::Ctx;
    use lazymkv_platform::fakes::{MemoryConnector, MemoryIpc};
    use lazymkv_platform::{ConnectError, IpcConnector, IpcStream, IpcTransport};
    use serde_json::{json, Value};
    use std::io::{BufRead, Write};
    use std::path::Path;
    use std::thread::{self, JoinHandle};

    const SNAPSHOT: &str = r#"{"v":1,"type":"snapshot","id":null,"payload":{"jobs":[]}}"#;

    fn call(argv: &[&str], connector: Option<&dyn IpcConnector>, stdin: &[u8], cwd: &Path) -> (i32, String, String) {
        let ctx = Ctx::for_test(cwd);
        let mut input = stdin;
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        let code = run(&argv, Env { ctx: &ctx, connector, stdin: &mut input, out: &mut out, err: &mut err, interactive: false });
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    /// Accepts one connection, writes `before`; with `answer` Some, reads one request line and writes the answer;
    /// then closes the connection. Returns the request line, or "" when none was read; None when nothing connected
    /// before the test dropped its connector (`finish`), which makes `accept` fail instead of waiting forever.
    fn peer(ipc: MemoryIpc, before: Vec<String>, answer: Option<Vec<String>>) -> JoinHandle<Option<String>> {
        thread::spawn(move || {
            let Ok(mut stream) = ipc.accept() else {
                return None;
            };
            let send = |lines: &[String], stream: &mut lazymkv_platform::IpcStream| {
                for line in lines {
                    write!(stream.writer, "{}\n", line.trim_end_matches('\n')).unwrap();
                }
                stream.writer.flush().unwrap();
            };
            send(&before, &mut stream);
            let mut request = String::new();
            if let Some(lines) = answer {
                stream.reader.read_line(&mut request).unwrap();
                send(&lines, &mut stream);
            }
            Some(request)
        })
    }

    /// Drops the test's only connector, so a peer still waiting in `accept` fails at once, then returns the peer's
    /// request line. The test fails here, rather than hanging, when lazymkvctl never connected.
    fn finish(server: JoinHandle<Option<String>>, connector: MemoryConnector) -> String {
        drop(connector);
        let request = server.join().expect("the scripted peer's thread panicked; its message is printed above");
        request.expect("lazymkvctl never connected to the scripted peer")
    }

    fn request_of(line: &str) -> Value {
        serde_json::from_str(line.trim_end()).unwrap()
    }

    /// Runs `lazymkvctl <argv>` against a peer that answers `score` with `counted`; returns the request and the output.
    fn scored(argv: &[&str], counted: &Score) -> (Value, i32, String, String) {
        let scratch = Scratch::new("ctl-score");
        let (ipc, connector) = MemoryIpc::new();
        let reply = reply_ok(Some(1), serde_json::to_value(counted).unwrap());
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply]));
        let (code, out, err) = call(argv, Some(&connector), b"", &scratch.0);
        (request_of(&finish(server, connector)), code, out, err)
    }

    fn row(discs: u32, corrected: u32, ripped_again: u32) -> Row {
        Row { discs, corrected, ripped_again }
    }

    /// Made-up counts; the first filing is in the last second of 3 January 2027, UTC.
    fn made_up_score() -> Score {
        Score {
            since_unix: Some(1_798_934_400 + 86_399),
            without_question: row(17, 1, 1),
            after_question: row(5, 0, 0),
            after_failure: row(1, 0, 0),
            reasons: vec![(ReviewReason::SubtitleAmbiguous, 4), (ReviewReason::PathCollision, 2)],
            waiting: 2,
            failed: 1,
            at_work: 0,
            discarded: 1,
            gaps: 0,
            elsewhere: 11,
        }
    }

    #[test]
    fn score_prints_the_counts_in_words() {
        let (request, code, out, err) = scored(&["score"], &made_up_score());
        assert_eq!((request["type"].as_str(), &request["payload"]), (Some("score"), &Value::Null));
        assert_eq!((code, err.as_str()), (0, ""));
        let expected = "\
Discs filed since 3 Jan 2027: 23
  without a question    17    1 corrected later, 1 ripped again
  after a question       5    0 corrected later, 0 ripped again
  after a failure        1    0 corrected later, 0 ripped again

Why lazymkv asked (one disc can have several reasons):
  subtitle_ambiguous     4
  path_collision         2

Not filed: 2 wait for your answer, 1 failed, 0 at work, 1 discarded
Left out: 0 with a gap in their history, 11 first ripped for other library folders
A file you rename, move or replace by hand is not counted: lazymkv does not see it.
These counts stay on this computer.
";
        assert_eq!(out, expected);
    }

    #[test]
    fn score_with_nothing_filed_and_nothing_asked_says_so() {
        let (_, code, out, _) = scored(&["score"], &Score::default());
        let expected = "\
No disc has been filed into these library folders yet.

Not filed: 0 wait for your answer, 0 failed, 0 at work, 0 discarded
Left out: 0 with a gap in their history, 0 first ripped for other library folders
A file you rename, move or replace by hand is not counted: lazymkv does not see it.
These counts stay on this computer.
";
        assert_eq!((code, out.as_str()), (0, expected));
    }

    /// Discs that were only left out may have been filed, so the first line speaks of the counted ones alone; one held
    /// disc "waits".
    #[test]
    fn score_with_only_left_out_discs_filed_says_none_of_the_counted_ones() {
        let counted = Score { waiting: 1, gaps: 1, elsewhere: 2, ..Score::default() };
        let (_, code, out, _) = scored(&["score"], &counted);
        let expected = "\
None of the discs counted here has been filed yet.

Not filed: 1 waits for your answer, 0 failed, 0 at work, 0 discarded
Left out: 1 with a gap in their history, 2 first ripped for other library folders
A file you rename, move or replace by hand is not counted: lazymkv does not see it.
These counts stay on this computer.
";
        assert_eq!((code, out.as_str()), (0, expected));
    }

    /// The columns grow with the largest number, and the reasons are padded to the longest one printed.
    #[test]
    fn score_columns_grow_with_the_numbers() {
        let counted = Score {
            since_unix: Some(1_798_934_400),
            without_question: row(104, 12, 3),
            after_question: row(2, 0, 0),
            reasons: vec![(ReviewReason::RememberedStreamsDiffer, 2), (ReviewReason::ReadErrors, 1)],
            ..Score::default()
        };
        let (_, _, out, _) = scored(&["score"], &counted);
        let expected = "\
Discs filed since 3 Jan 2027: 106
  without a question    104    12 corrected later, 3 ripped again
  after a question        2     0 corrected later, 0 ripped again
  after a failure         0     0 corrected later, 0 ripped again

Why lazymkv asked (one disc can have several reasons):
  remembered_streams_differ      2
  read_errors                    1
";
        assert!(out.starts_with(expected), "{out}");
    }

    /// Reasons shorter than the rows' labels are padded to them, so the numbers stay in one column.
    #[test]
    fn score_reasons_line_up_with_the_rows_when_they_are_short() {
        let counted = Score {
            since_unix: Some(1_798_934_400),
            after_question: row(3, 0, 0),
            reasons: vec![(ReviewReason::ReadErrors, 3)],
            ..Score::default()
        };
        let (_, _, out, _) = scored(&["score"], &counted);
        assert!(out.contains("  after a failure       0    0 corrected"), "{out}");
        assert!(out.contains("\n  read_errors           3\n"), "{out}");
    }

    #[test]
    fn score_json_prints_the_engines_answer() {
        let (request, code, out, err) = scored(&["score", "--json"], &made_up_score());
        assert_eq!(request["type"], "score");
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with("{\n \"since_unix\": 1799020799,\n"), "{out}");
        assert_eq!(serde_json::from_str::<Score>(&out).unwrap(), made_up_score());
    }

    #[test]
    fn score_takes_only_json() {
        let scratch = Scratch::new("ctl-score-usage");
        for argv in [&["score", "all"][..], &["score", "--json", "x"], &["score", "--all"]] {
            let (code, out, err) = call(argv, None, b"", &scratch.0);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            assert!(err.starts_with("usage: lazymkvctl score | score --json\n"), "{err}");
        }
    }

    #[test]
    fn a_settings_file_over_4_mib_is_refused_before_connecting_with_exit_2() {
        let scratch = Scratch::new("ctl-settings-long");
        let file = scratch.write_path("big.json", &format!("{{\"staging_root\": \"{}\"}}", "a".repeat(MAX_LINE_BYTES)));
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["settings", "set", file.to_str().unwrap()], Some(&connector), b"", &scratch.0);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, [
            "usage: lazymkvctl settings get | settings set FILE".to_string(),
            format!("lazymkvctl settings: error: {REQUEST_TOO_LONG}"),
            String::new(),
        ].join("\n"));
        assert_eq!(REQUEST_TOO_LONG, "the request is longer than 4 MiB, the most the engine reads in one line");
    }

    #[test]
    fn a_secret_value_over_4_mib_is_refused_without_echoing_it() {
        let scratch = Scratch::new("ctl-secret-long");
        let value = "token-sentinel-5d2e".repeat(MAX_LINE_BYTES / 19 + 1);
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["secret", "set", "tmdb_token"], Some(&connector), value.as_bytes(), &scratch.0);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, [
            "usage: lazymkvctl secret set NAME | secret unset NAME | secret stored NAME".to_string(),
            format!("lazymkvctl secret: error: {REQUEST_TOO_LONG}"),
            String::new(),
        ].join("\n"));
        assert!(!err.contains("token-sentinel-5d2e"));
    }

    #[test]
    fn a_relayed_request_over_4_mib_is_refused_before_connecting() {
        let scratch = Scratch::new("ctl-relay-long");
        let job = "a".repeat(MAX_LINE_BYTES);
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["plan", "--job", &job], Some(&connector), b"", &scratch.0);
        assert_eq!((code, out.as_str(), err), (2, "", format!("lazymkvctl plan: error: {REQUEST_TOO_LONG}\n")));
    }

    /// The engine counts a line without its newline (`core::ipc`, MAX_LINE_BYTES), so a line of exactly MAX_LINE_BYTES
    /// bytes is sent and one byte more is refused.
    #[test]
    fn a_request_of_exactly_the_limit_is_sent() {
        let scratch = Scratch::new("ctl-limit");
        // preserve_order keeps the envelope's field order and the payload's insertion order.
        let empty = r#"{"v":1,"type":"secret_set","id":1,"payload":{"name":"tmdb_token","value":""}}"#;
        let value = "a".repeat(MAX_LINE_BYTES - empty.len());
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), Value::Null)]));
        let (code, out, err) = call(&["secret", "set", "tmdb_token"], Some(&connector), value.as_bytes(), &scratch.0);
        let line = finish(server, connector);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
        assert_eq!(line.trim_end_matches('\n').len(), MAX_LINE_BYTES);
        let longer = format!("{value}a");
        let refusing = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, _, err) = call(&["secret", "set", "tmdb_token"], Some(&refusing), longer.as_bytes(), &scratch.0);
        assert_eq!(code, 2);
        assert!(err.ends_with(&format!("lazymkvctl secret: error: {REQUEST_TOO_LONG}\n")), "{err}");
    }

    /// A6: the owner types the TMDb token on standard input; lazymkvctl sends it once in `secret_set` and prints nothing.
    #[test]
    fn secret_set_tmdb_token_reads_stdin_and_sends_it_once() {
        let scratch = Scratch::new("ctl-token");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), Value::Null)]));
        let (code, out, err) = call(&["secret", "set", "tmdb_token"], Some(&connector), b"token-sentinel-5d2e\r\n", &scratch.0);
        let line = finish(server, connector);
        assert_eq!(request_of(&line), json!({"v": 1, "type": "secret_set", "id": 1,
                                              "payload": {"name": "tmdb_token", "value": "token-sentinel-5d2e"}}));
        assert_eq!(line.matches("token-sentinel-5d2e").count(), 1);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    }

    #[test]
    fn no_connector_exits_4_with_the_no_transport_message() {
        let scratch = Scratch::new("ctl-none");
        for argv in [&["status"][..], &["retry", "a-1"], &["plan", "--job", "a-1"]] {
            let (code, out, err) = call(argv, None, b"", &scratch.0);
            assert_eq!((code, out.as_str(), err), (4, "", format!("{NO_TRANSPORT}\n")), "{argv:?}");
        }
    }

    #[test]
    fn each_connect_error_exits_4_with_its_message() {
        let scratch = Scratch::new("ctl-connect");
        let cases = [
            (ConnectError::NotRunning, NOT_RUNNING),
            (ConnectError::Refused, REFUSED),
            (ConnectError::NotElevated, NOT_ELEVATED),
            (ConnectError::NoTransport, NO_TRANSPORT),
        ];
        for (error, message) in cases {
            let connector = MemoryConnector::failing(error);
            let (code, out, err) = call(&["status"], Some(&connector), b"", &scratch.0);
            assert_eq!((code, out.as_str(), err), (4, "", format!("{message}\n")));
        }
    }

    /// A pipe with no engine behind it, whose data folder holds what an engine left there, or nothing.
    struct Down(Option<StartRefused>);

    impl IpcConnector for Down {
        fn connect(&self) -> Result<IpcStream, ConnectError> {
            Err(ConnectError::NotRunning)
        }

        fn last_refusal(&self) -> Option<StartRefused> {
            self.0.clone()
        }
    }

    #[test]
    fn a_command_without_an_engine_says_why_the_last_start_was_refused() {
        let scratch = Scratch::new("ctl-refused");
        let refused = StartRefused {
            time: 1_767_225_600,
            version: "0.1.0".to_string(),
            message: "the drive watcher could not start".to_string(),
        };
        let why = "The last start was refused (2026-01-01 00:00 UTC, lazymkv 0.1.0): the drive watcher could not start";
        // The engine commands, the relay and the three that hold a conversation all connect.
        let discard: &[&str] = &["discard", "a-1", "--yes"];
        let keep: [&[&str]; 2] = [&["keep"], &["keep", "set", "cuts=every"]];
        let others = [&["status"][..], &["stop"], &["plan", "--job", "a-1"], &["review", "a-1"], discard];
        for argv in others.into_iter().chain(keep) {
            let (code, out, err) = call(argv, Some(&Down(Some(refused.clone()))), b"", &scratch.0);
            assert_eq!((code, out.as_str(), err), (4, "", format!("{NOT_RUNNING}\n{why}\n")), "{argv:?}");
            let (code, out, err) = call(argv, Some(&Down(None)), b"", &scratch.0);
            assert_eq!((code, out.as_str(), err), (4, "", format!("{NOT_RUNNING}\n")), "{argv:?}");
        }
        // The hours and minutes, and a time no clock shows.
        let late = StartRefused { time: 1_767_225_600 + 23 * 3600 + 59 * 60 + 59, ..refused.clone() };
        let (_, _, err) = call(&["status"], Some(&Down(Some(late))), b"", &scratch.0);
        assert!(err.contains("(2026-01-01 23:59 UTC, "), "{err}");
        let endless = Down(Some(StartRefused { time: u64::MAX, ..refused }));
        let (code, _, _) = call(&["status"], Some(&endless), b"", &scratch.0);
        assert_eq!(code, 4);
    }

    #[test]
    fn engine_command_argument_errors_exit_2_without_connecting() {
        let scratch = Scratch::new("ctl-args");
        let list = scratch.write_path("list.json", "[1]");
        let missing = scratch.0.join("missing.json");
        let (list, missing) = (list.to_str().unwrap(), missing.to_str().unwrap());
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let cases: Vec<(Vec<&str>, &[u8], &str)> = vec![
            (vec!["status", "x"], b"", "status"),
            (vec!["watch", "x"], b"", "watch"),
            (vec!["history", "--before"], b"", "history"),
            (vec!["settings"], b"", "settings"),
            (vec!["settings", "put"], b"", "settings"),
            (vec!["settings", "set"], b"", "settings"),
            (vec!["settings", "set", missing], b"", "settings"),
            (vec!["settings", "set", list], b"", "settings"),
            (vec!["secret", "set"], b"", "secret"),
            (vec!["secret", "set", "tmdb_token"], b"", "secret"),
            (vec!["secret", "unset"], b"", "secret"),
            (vec!["secret", "stored"], b"", "secret"),
            (vec!["secret", "stored", "a", "b"], b"", "secret"),
            (vec!["check-value"], b"x", "check-value"),
            (vec!["check-value", "tmdb_token"], b"", "check-value"),
            (vec!["check-value", "--plain", "tmdb_token"], b"x", "check-value"),
            (vec!["make-folder"], b"", "make-folder"),
            (vec!["make-folder", "/a", "/b"], b"", "make-folder"),
            (vec!["selftest", "--all"], b"", "selftest"),
            (vec!["selftest", "--plain=yes"], b"", "selftest"),
            (vec!["retry"], b"", "retry"),
            (vec!["cancel", "a-1", "b-1"], b"", "cancel"),
            (vec!["approve"], b"", "approve"),
            (vec!["stop", "--now"], b"", "stop"),
            (vec!["stop", "--for", "lunch"], b"", "stop"),
            (vec!["stop", "--for", "stop"], b"", "stop"),
            (vec!["stop", "--for"], b"", "stop"),
            (vec!["sessions", "close"], b"", "sessions"),
            (vec!["sessions", "forget"], b"", "sessions"),
            (vec!["sessions", "frob", "X"], b"", "sessions"),
            (vec!["sessions", "close", "A", "B"], b"", "sessions"),
            (vec!["sessions", "x"], b"", "sessions"),
            (vec!["folders", "forget"], b"", "folders"),
            (vec!["folders", "frob", "X"], b"", "folders"),
            (vec!["folders", "forget", "A", "B"], b"", "folders"),
            (vec!["folders", "--json"], b"", "folders"),
        ];
        for (argv, stdin, name) in cases {
            let (code, out, err) = call(&argv, Some(&connector), stdin, &scratch.0);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            assert!(err.starts_with("usage: lazymkvctl "), "{argv:?}: {err}");
            assert!(err.contains(&format!("lazymkvctl {name}: error: ")), "{argv:?}: {err}");
            assert!(!err.contains(NOT_RUNNING), "{argv:?} connected: {err}");
        }
    }

    #[test]
    fn retune_jobs_without_a_spec_exits_2() {
        let scratch = Scratch::new("ctl-retune-nospec");
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["retune", "--jobs"], Some(&connector), b"", &scratch.0);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("the following arguments are required: --spec"), "{err}");
        assert!(!err.contains(NOT_RUNNING), "{err}");
    }

    #[test]
    fn status_prints_the_first_snapshots_payload() {
        let scratch = Scratch::new("ctl-status");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], None);
        let (code, out, err) = call(&["status"], Some(&connector), b"", &scratch.0);
        finish(server, connector);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "{\n \"jobs\": []\n}\n", ""));
    }

    #[test]
    fn watch_prints_pushes_until_the_connection_closes() {
        let scratch = Scratch::new("ctl-watch");
        let (ipc, connector) = MemoryIpc::new();
        let lines = vec![
            SNAPSHOT.to_string(),
            r#"{"v":1,"type":"job_update","id":null,"payload":{"id":"a-1"}}"#.to_string(),
            r#"{"v":1,"type":"progress","id":null,"payload":{"job":"a-1","step":"RipTitle","title":"t00-00800","fraction":0.5}}"#
                .to_string(),
        ];
        let server = peer(ipc, lines.clone(), None);
        let (code, out, err) = call(&["watch"], Some(&connector), b"", &scratch.0);
        assert_eq!(finish(server, connector), "");
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out, lines.join("\n") + "\n");
    }

    #[test]
    fn each_engine_command_sends_its_design_part_9_3_request() {
        let scratch = Scratch::new("ctl-requests");
        let selftest_push = r#"{"v":1,"type":"selftest_result","id":null,"payload":{"checks":[]}}"#.to_string();
        let cases: Vec<(Vec<&str>, &str, Value, &str)> = vec![
            (vec!["history"], "history", json!({"before": null}), "[]\n"),
            (vec!["history", "--before", "a-1"], "history", json!({"before": "a-1"}), "[]\n"),
            (vec!["selftest"], "run_selftest", Value::Null, "{\n \"checks\": []\n}\n"),
            (vec!["selftest", "--plain"], "run_selftest", Value::Null, ""),
            (vec!["selftest", "drive", "java"], "run_selftest", json!({"names": ["drive", "java"]}),
                "{\n \"checks\": []\n}\n"),
            (vec!["selftest", "drive", "--plain", "java"], "run_selftest", json!({"names": ["drive", "java"]}), ""),
            (vec!["secret", "stored", "tmdb_token"], "secret_stored", json!({"name": "tmdb_token"}), ""),
            (vec!["retry", "a-1"], "retry", json!({"job": "a-1"}), ""),
            (vec!["cancel", "a-1"], "cancel", json!({"job": "a-1"}), ""),
            (vec!["rip-again", "a-1"], "rip_again", json!({"job": "a-1"}), ""),
            (vec!["approve", "a-1"], "review_action", json!({"job": "a-1", "action": "approve"}), ""),
            (vec!["stop"], "shutdown", json!({"force": false}), ""),
            (vec!["stop", "--force"], "shutdown", json!({"force": true}), ""),
            (vec!["stop", "--for", "update"], "shutdown", json!({"force": false, "reason": "update"}), ""),
            (vec!["stop", "--force", "--for=restart"], "shutdown", json!({"force": true, "reason": "restart"}), ""),
            (vec!["stop", "--wait"], "shutdown", json!({"force": false, "wait": true}), ""),
            (vec!["stop", "--wait", "--for", "update"], "shutdown",
                json!({"force": false, "wait": true, "reason": "update"}), ""),
            (vec!["sessions"], "sessions", Value::Null, "[]\n"),
            (vec!["sessions", "close", "900201-s01"], "session_action",
                json!({"id": "900201-s01", "action": "close"}), ""),
            (vec!["sessions", "forget", "900201-s01"], "session_action",
                json!({"id": "900201-s01", "action": "forget"}), ""),
            (vec!["folders"], "folders", Value::Null,
                "No folder is remembered for the library folders set now.\n"),
            (vec!["folders", "forget", "movie-900001"], "folder_action",
                json!({"id": "movie-900001", "action": "forget"}),
                "Forgotten. The next disc of it is looked up again.\n"),
        ];
        for (argv, kind, payload, printed) in cases {
            let (ipc, connector) = MemoryIpc::new();
            let answer = vec![selftest_push.clone(), reply_ok(Some(1), json!([]))];
            let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(answer));
            let (code, out, err) = call(&argv, Some(&connector), b"", &scratch.0);
            let request = request_of(&finish(server, connector));
            // The peer's self-test has no rows, so each one that is named is told on standard error.
            let named = payload["names"].as_array().into_iter().flatten();
            let mut told: String = named.map(|name| format!("lazymkvctl: the engine sent no row {name}\n")).collect();
            if payload["wait"] == true {
                told = WAITING.to_string();
            }
            assert_eq!(request, json!({"v": 1, "type": kind, "id": 1, "payload": payload}), "{argv:?}");
            assert_eq!((code, out.as_str(), err), (0, printed, told), "{argv:?}");
        }
    }

    /// What `stop --wait` says on standard error, letter for letter (WR-R20).
    const WAITING: &str = "lazymkvctl: lazymkv stops as soon as no step runs, which can take an hour or more. To take \
                           this back, end this command.\n";

    /// An engine that ends before its `ok` leaves the stop unconfirmed, so `stop --wait` says so as a plain stop does:
    /// with a `stopping` line first, or with none.
    #[test]
    fn stop_wait_with_no_ok_before_the_end_exits_4() {
        let scratch = Scratch::new("ctl-stop-wait");
        let stopping = r#"{"v":1,"type":"stopping","id":null,"payload":{"reason":"restart"}}"#.to_string();
        for last in [vec![stopping], Vec::new()] {
            let (ipc, connector) = MemoryIpc::new();
            let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(last));
            let (code, out, err) = call(&["stop", "--wait"], Some(&connector), b"", &scratch.0);
            finish(server, connector);
            assert_eq!((code, out.as_str(), err), (4, "", format!("{WAITING}{}\n", super::CLOSED)));
        }
    }

    /// A connection whose writer fails at its first write, so that no request goes out.
    struct Unwritable;

    impl IpcConnector for Unwritable {
        fn connect(&self) -> Result<IpcStream, ConnectError> {
            struct Broken;
            impl Write for Broken {
                fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                    Err(std::io::ErrorKind::BrokenPipe.into())
                }
                fn flush(&mut self) -> std::io::Result<()> {
                    Ok(())
                }
            }
            Ok(IpcStream { reader: Box::new(std::io::empty()), writer: Box::new(Broken) })
        }
    }

    /// The waiting line is written before the request goes out, so it is there even when the request cannot be sent.
    #[test]
    fn stop_wait_says_that_it_waits_before_it_asks() {
        let scratch = Scratch::new("ctl-stop-order");
        let (code, out, err) = call(&["stop", "--wait"], Some(&Unwritable), b"", &scratch.0);
        assert_eq!((code, out.as_str(), err), (4, "", format!("{WAITING}{}\n", super::CLOSED)));
    }

    /// With no engine there is nothing to wait for, and nothing says so.
    #[test]
    fn stop_wait_with_no_engine_says_only_that() {
        let scratch = Scratch::new("ctl-stop-none");
        let down = Down(None);
        let (code, out, err) = call(&["stop", "--wait"], Some(&down), b"", &scratch.0);
        assert_eq!((code, out.as_str(), err), (4, "", format!("{NOT_RUNNING}\n")));
    }

    #[test]
    fn stop_takes_force_or_wait_and_not_both() {
        let scratch = Scratch::new("ctl-stop-both");
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        for argv in [["stop", "--force", "--wait"], ["stop", "--wait", "--force"]] {
            let (code, out, err) = call(&argv, Some(&connector), b"", &scratch.0);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            let told = "usage: lazymkvctl stop [--force | --wait] [--for restart|update]\n";
            assert!(err.starts_with(told), "{argv:?}: {err}");
            let why = "lazymkvctl stop: error: argument --wait: not allowed with argument --force\n";
            assert!(err.ends_with(why), "{argv:?}: {err}");
        }
    }

    /// Runs `lazymkvctl <argv>` against a peer that answers a self-test with every row it has, as an engine does that
    /// knows no names: a row that passed, one that failed and one of a newer engine.
    fn selftested(argv: &[&str]) -> (i32, String, String) {
        let row = |name: &str, code: &str, detail: &str| {
            json!({"name": name, "ok": code == "ok", "detail": detail, "path": null, "version": null, "found": null,
                   "busy": false, "code": code})
        };
        let rows = [row("tmdb_token", "ok", "TMDb answered 200 to the token"),
            row("ffmpeg", "not_found", "ffmpeg was not found"), row("moon_phase", "eclipse", "the moon is gone")];
        selftest_of(argv, json!({"checks": rows, "finished_unix": 1_792_800_000}))
    }

    /// Runs `lazymkvctl <argv>` against a peer whose self-test is `payload`.
    fn selftest_of(argv: &[&str], payload: Value) -> (i32, String, String) {
        let push = json!({"v": 1, "type": "selftest_result", "id": null, "payload": payload});
        let scratch = Scratch::new("ctl-selftest");
        let (ipc, connector) = MemoryIpc::new();
        let answer = vec![push.to_string(), reply_ok(Some(1), Value::Null)];
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(answer));
        let printed = call(argv, Some(&connector), b"", &scratch.0);
        finish(server, connector);
        printed
    }

    /// EP-R25. A row that failed leaves the exit code 0.
    #[test]
    fn selftest_plain_prints_a_sentence_for_each_row() {
        let token = "tmdb_token: TMDb accepts this key.\n";
        let ffmpeg = "ffmpeg: A part of lazymkv is missing. Install lazymkv again. Your settings stay.\n";
        let newer = "moon_phase: the moon is gone\n";
        for (argv, printed) in [
            (&["selftest", "--plain"][..], [token, ffmpeg, newer].concat()),
            (&["selftest", "--plain", "tmdb_token"], token.to_string()),
            (&["selftest", "moon_phase", "ffmpeg", "--plain"], [ffmpeg, newer].concat()),
        ] {
            assert_eq!(selftested(argv), (0, printed, String::new()), "{argv:?}");
        }
    }

    #[test]
    fn selftest_with_names_prints_only_these_rows() {
        let names = |argv: &[&str]| -> Vec<String> {
            let (code, out, err) = selftested(argv);
            assert_eq!((code, err.as_str()), (0, ""), "{argv:?}");
            let result: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(result["finished_unix"], json!(1_792_800_000));
            result["checks"].as_array().unwrap().iter().map(|row| row["name"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(names(&["selftest"]), ["tmdb_token", "ffmpeg", "moon_phase"]);
        assert_eq!(names(&["selftest", "ffmpeg"]), ["ffmpeg"]);
    }

    /// An older engine may not know a row that is asked for. The rows it has are printed, and the exit code stays 0.
    #[test]
    fn selftest_names_each_row_that_the_engine_did_not_send() {
        let missing = "lazymkvctl: the engine sent no row \"moon\"\nlazymkvctl: the engine sent no row \"sun\"\n";
        let argv = ["selftest", "--plain", "moon", "tmdb_token", "sun", "moon"];
        assert_eq!(selftested(&argv), (0, "tmdb_token: TMDb accepts this key.\n".to_string(), missing.to_string()));
        let (code, out, err) = selftested(&["selftest", "moon", "sun"]);
        assert_eq!((code, err.as_str()), (0, missing));
        assert_eq!(serde_json::from_str::<Value>(&out).unwrap()["checks"], json!([]));
    }

    #[test]
    fn selftest_plain_refuses_an_answer_that_is_no_selftest() {
        for payload in [Value::Null, json!({"checks": 3}), json!({"checks": [{"name": "ffmpeg"}]})] {
            let printed = selftest_of(&["selftest", "--plain"], payload.clone());
            let refused = "lazymkvctl: the engine's reply is not a self-test result\n";
            assert_eq!(printed, (4, String::new(), refused.to_string()), "{payload}");
        }
    }

    #[test]
    fn selftest_says_its_usage() {
        let scratch = Scratch::new("ctl-selftest-usage");
        let (code, out, err) = call(&["selftest", "--all"], None, b"", &scratch.0);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, "usage: lazymkvctl selftest [--plain] [NAME ...]\n\
                         lazymkvctl selftest: error: unrecognized arguments: --all\n");
    }

    /// Sentence 10: the words of the two argument errors of `sessions`.
    #[test]
    fn the_sessions_argument_errors_use_sentence_10() {
        let scratch = Scratch::new("ctl-sessions-args");
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let usage = "usage: lazymkvctl sessions | sessions close ID | sessions forget ID";
        for (argv, last) in [
            (vec!["sessions", "frob", "X"], "invalid choice: 'frob' (choose from 'close', 'forget')"),
            (vec!["sessions", "close"], "the following arguments are required: ID"),
            (vec!["sessions", "close", "A", "B"], "unrecognized arguments: B"),
        ] {
            let (code, out, err) = call(&argv, Some(&connector), b"", &scratch.0);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            assert_eq!(err, format!("{usage}\nlazymkvctl sessions: error: {last}\n"), "{argv:?}");
        }
    }

    /// Runs `lazymkvctl folders` against a peer that answers with `rows`; returns the exit code and the output.
    fn folders_listed(rows: Value) -> (i32, String, String) {
        let scratch = Scratch::new("ctl-folders");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), rows)]));
        let ran = call(&["folders"], Some(&connector), b"", &scratch.0);
        finish(server, connector);
        ran
    }

    /// Sentence 7 of the library folders plan, in the engine's order.
    #[test]
    fn folders_prints_a_line_for_each_entry() {
        let row = |id: &str, title: &str, folder: Value| {
            json!({"id": id, "kind": "movie", "title": title, "folder": folder})
        };
        let rows = json!([
            row("movie-900001", "Synthetic Movie", json!("Synthetic Movie (2001)")),
            row("tv-900201", "Stand-in Show", Value::Null),
        ]);
        let text = "movie-900001  Synthetic Movie  goes into  Synthetic Movie (2001)\n\
                    tv-900201  Stand-in Show  goes into  a folder of its own\n";
        assert_eq!(folders_listed(rows), (0, text.to_string(), String::new()));
    }

    /// A title is TMDb's and a folder's name is whatever the share holds: neither can move the cursor or hide a word.
    #[test]
    fn folders_prints_titles_and_names_without_hiding_characters() {
        let rows = json!([{"id": "movie-900001", "kind": "movie", "title": "Synth\u{1b}[2Ketic\u{202e}",
                           "folder": "By\r\nHand\u{200b}"}]);
        let text = "movie-900001  Synth[2Ketic  goes into  ByHand\n";
        assert_eq!(folders_listed(rows), (0, text.to_string(), String::new()));
    }

    #[test]
    fn a_folders_reply_that_is_no_list_of_folders_exits_4() {
        for rows in [Value::Null, json!([1]), json!([{"id": "movie-900001"}])] {
            let said = "lazymkvctl: the engine's reply is not a list of folders\n";
            assert_eq!(folders_listed(rows), (4, String::new(), said.to_string()));
        }
    }

    #[test]
    fn the_folders_argument_errors_name_what_is_wrong() {
        let scratch = Scratch::new("ctl-folders-args");
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        for (argv, last) in [
            (vec!["folders", "close", "X"], "invalid choice: 'close' (choose from 'forget')"),
            (vec!["folders", "forget"], "the following arguments are required: ID"),
            (vec!["folders", "forget", "A", "B"], "unrecognized arguments: B"),
        ] {
            let (code, out, err) = call(&argv, Some(&connector), b"", &scratch.0);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            let usage = "usage: lazymkvctl folders | folders forget ID";
            assert_eq!(err, format!("{usage}\nlazymkvctl folders: error: {last}\n"), "{argv:?}");
        }
    }

    #[test]
    fn secret_set_sends_stdins_text_without_its_last_newline() {
        let scratch = Scratch::new("ctl-secret");
        for (name, stdin, value) in [
            ("tmdb_token", &b"tok-123\r\n"[..], "tok-123"),
            (r"share:\\nas\media", &b"user\npass\n"[..], "user\npass"),
        ] {
            let (ipc, connector) = MemoryIpc::new();
            let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), Value::Null)]));
            let (code, out, err) = call(&["secret", "set", name], Some(&connector), stdin, &scratch.0);
            let request = request_of(&finish(server, connector));
            assert_eq!(request["type"], "secret_set");
            assert_eq!(request["payload"], json!({"name": name, "value": value}));
            assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
        }
    }

    /// Runs `lazymkvctl <argv>` against a peer that answers the row `row`; returns the request and what was printed.
    fn row_answered(argv: &[&str], stdin: &[u8], row: Value) -> (Value, (i32, String, String)) {
        let scratch = Scratch::new("ctl-check-value");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), row)]));
        let printed = call(argv, Some(&connector), stdin, &scratch.0);
        (request_of(&finish(server, connector)), printed)
    }

    /// A check's row as the engine sends it.
    fn check_row(name: &str, ok: bool, code: &str) -> Value {
        json!({"name": name, "ok": ok, "detail": "the engine's text", "path": null, "version": null, "found": null,
               "busy": false, "code": code, "host": "homeserver", "minimum": null, "free_bytes": null})
    }

    #[test]
    fn check_value_sends_stdins_value_and_prints_a_sentence() {
        let said = |code: i32, text: &str| (code, format!("{text}\n"), String::new());
        let login = r"share:\\homeserver\media";
        for (name, stdin, value, (ok, code), printed) in [
            ("tmdb_token", &b"tok-123\r\n"[..], "tok-123", (true, "ok"), said(0, "TMDb accepts this key.")),
            (login, b"user\npass\n", "user\npass", (false, "login_refused"),
                said(1, "homeserver did not accept this name and password.")),
            // It passes, and so does its exit code.
            ("webhook_url", b" ", " ", (true, "switched_off"), said(0, "Switched off.")),
            ("movies_root", b"D:\\Movies", r"D:\Movies", (false, "failed"), said(1, "the engine's text")),
        ] {
            let row = check_row(name, ok, code);
            let (request, out) = row_answered(&["check-value", name], stdin, row.clone());
            let payload = json!({"name": name, "value": value});
            assert_eq!(request, json!({"v": 1, "type": "check_value", "id": 1, "payload": payload}));
            assert_eq!(out, printed, "{name}");
            let (_, (exit, out, err)) = row_answered(&["check-value", name, "--json"], stdin, row.clone());
            assert_eq!((exit, err.as_str()), (printed.0, ""));
            assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), row);
        }
    }

    #[test]
    fn make_folder_sends_the_path_and_prints_a_sentence() {
        for (ok, code, printed) in [
            (true, "ok", "The folder is there now.\n"),
            (false, "missing", "The folder above it does not exist either. Choose another one.\n"),
        ] {
            let argv = ["make-folder", r"D:\Movies"];
            let (request, out) = row_answered(&argv, b"never read", check_row("folder", ok, code));
            let payload = json!({"path": r"D:\Movies"});
            assert_eq!(request, json!({"v": 1, "type": "make_folder", "id": 1, "payload": payload}));
            assert_eq!(out, (i32::from(!ok), printed.to_string(), String::new()));
        }
    }

    #[test]
    fn an_answer_that_is_no_check_exits_4() {
        let commands = ["check-value tmdb_token", "check-value tmdb_token --json", "make-folder /a"];
        for argv in commands.map(|command| command.split(' ').collect::<Vec<_>>()) {
            let (_, printed) = row_answered(&argv, b"x", json!({"name": 3}));
            let refused = "lazymkvctl: the engine's reply is not a check\n";
            assert_eq!(printed, (4, String::new(), refused.to_string()), "{argv:?}");
        }
    }

    /// Other programs can read the words of a command line, and a shell keeps them, so a value is no word. The refusal
    /// does not print it once more.
    #[test]
    fn a_value_among_the_words_is_refused_without_it() {
        let scratch = Scratch::new("ctl-check-value-word");
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        for argv in [
            &["check-value", "tmdb_token", "sentinel-5d1e"][..],
            &["check-value", "tmdb_token", "--sentinel-5d1e"],
            &["check-value", "tmdb_token", "--json=sentinel-5d1e"],
        ] {
            let (code, out, err) = call(argv, Some(&connector), b"typed", &scratch.0);
            assert_eq!((code, out.as_str()), (2, ""), "{argv:?}");
            assert_eq!(err, "usage: lazymkvctl check-value NAME [--json]\n\
                             lazymkvctl check-value: error: it takes one NAME, and reads the value from standard \
                             input\n", "{argv:?}");
        }
    }

    #[test]
    fn secret_unset_sends_the_name_and_reads_no_stdin() {
        let scratch = Scratch::new("ctl-secret-unset");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), Value::Null)]));
        // A value on standard input is never read, so it cannot reach the request.
        let (code, out, err) =
            call(&["secret", "unset", "tmdb_token"], Some(&connector), b"token-sentinel-5d2e\n", &scratch.0);
        let request = request_of(&finish(server, connector));
        assert_eq!(request, json!({"v": 1, "type": "secret_unset", "id": 1, "payload": {"name": "tmdb_token"}}));
        assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    }

    #[test]
    fn secret_with_another_action_is_an_argument_error() {
        let scratch = Scratch::new("ctl-secret-action");
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["secret", "forget", "tmdb_token"], Some(&connector), b"", &scratch.0);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, [
            "usage: lazymkvctl secret set NAME | secret unset NAME | secret stored NAME".to_string(),
            "lazymkvctl secret: error: invalid choice: 'forget' (choose from 'set', 'unset', 'stored')".to_string(),
            String::new(),
        ].join("\n"));
        let (code, out, err) = call(&["secret", "unset"], Some(&connector), b"", &scratch.0);
        let missing = "lazymkvctl secret: error: the following arguments are required: NAME";
        assert_eq!((code, out.as_str(), err.lines().last()), (2, "", Some(missing)));
        let (code, _, err) = call(&["secret", "unset", "a", "b"], Some(&connector), b"", &scratch.0);
        assert_eq!(code, 2, "{err}");
    }

    #[test]
    fn secret_with_no_action_names_its_actions() {
        let scratch = Scratch::new("ctl-secret-no-action");
        let connector = MemoryConnector::failing(ConnectError::NotRunning);
        let (code, out, err) = call(&["secret"], Some(&connector), b"", &scratch.0);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, [
            "usage: lazymkvctl secret set NAME | secret unset NAME | secret stored NAME".to_string(),
            "lazymkvctl secret: error: the following arguments are required: set, unset or stored".to_string(),
            String::new(),
        ].join("\n"));
    }

    #[test]
    fn an_error_reply_exits_1_with_its_message_and_problems() {
        let scratch = Scratch::new("ctl-error");
        let file = scratch.write_path("change.json", r#"{"cache_mb": "big"}"#);
        let (ipc, connector) = MemoryIpc::new();
        let problem = SettingsProblem { key: "cache_mb".to_string(), problem: "not a number".to_string() };
        let server = peer(
            ipc,
            vec![SNAPSHOT.to_string()],
            Some(vec![reply_error(Some(1), &"the settings were refused".to_string().into(), &[problem])]),
        );
        let (code, out, err) = call(&["settings", "set", file.to_str().unwrap()], Some(&connector), b"", &scratch.0);
        let request = request_of(&finish(server, connector));
        assert_eq!(request, json!({"v": 1, "type": "settings_set", "id": 1, "payload": {"cache_mb": "big"}}));
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (1, "", "lazymkvctl: the settings were refused\nlazymkvctl: cache_mb: not a number\n")
        );
    }

    #[test]
    fn an_exchange_sends_the_line_it_measured() {
        let scratch = Scratch::new("ctl-measured");
        let body = format!("{{\"staging_root\": \"{}\"}}", "a".repeat(70_000));
        let file = scratch.write_path("long.json", &body);
        let measured = Exchange::ask("settings_set", serde_json::from_str(&body).unwrap(), Answer::Nothing)
            .request
            .expect("an asking exchange keeps its request line");
        assert!(measured.len() > 70_000 && !measured.ends_with('\n'));
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), Value::Null)]));
        let (code, _, _) = call(&["settings", "set", file.to_str().unwrap()], Some(&connector), b"", &scratch.0);
        assert_eq!(code, 0);
        assert_eq!(finish(server, connector), format!("{measured}\n"));
    }

    #[test]
    fn a_connection_closed_before_the_reply_exits_4() {
        let scratch = Scratch::new("ctl-closed");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![]));
        let (code, out, err) = call(&["retry", "a-1"], Some(&connector), b"", &scratch.0);
        finish(server, connector);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (4, "", "lazymkvctl: the engine closed the connection before replying\n")
        );
    }

    #[test]
    fn a_relayed_command_prints_its_output_lines_and_exits_with_the_childs_code() {
        let scratch = Scratch::new("ctl-relay");
        let (ipc, connector) = MemoryIpc::new();
        let stdout = Push::CommandOutput { stream: OutputStream::Stdout, line: "{".to_string() };
        let stderr = Push::CommandOutput { stream: OutputStream::Stderr, line: "warning: x".to_string() };
        let server = peer(
            ipc,
            vec![SNAPSHOT.to_string()],
            Some(vec![
                push_line(&stdout, Some(1)),
                push_line(&stderr, Some(1)),
                r#"{"v":1,"type":"job_update","id":null,"payload":{"id":"a-1"}}"#.to_string(),
                reply_ok(Some(1), json!({"exit_code": 3})),
            ]),
        );
        let argv = ["decide", "--job", "a-1", "--title", "t00-00800"];
        let (code, out, err) = call(&argv, Some(&connector), b"", &scratch.0);
        let request = request_of(&finish(server, connector));
        assert_eq!(request, json!({"v": 1, "type": "command", "id": 1, "payload": {"words": argv}}));
        assert_eq!((code, out.as_str(), err.as_str()), (3, "{\n", "warning: x\n"));
    }

    /// The words a relayed command's `argv` sends, with `scratch` as lazymkvctl's working folder, and the exit code
    /// when the engine answers `exit_code` 5.
    fn relayed_words(argv: &[&str], scratch: &Scratch) -> (Value, i32) {
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), json!({"exit_code": 5}))]));
        let (code, _, err) = call(argv, Some(&connector), b"", &scratch.0);
        let request = request_of(&finish(server, connector));
        assert_eq!(err, "", "{argv:?}");
        (request["payload"]["words"].clone(), code)
    }

    /// `name` made absolute against `scratch`, as a word.
    fn under(scratch: &Scratch, name: &str) -> String {
        scratch.0.join(name).to_str().unwrap().to_string()
    }

    /// V10's ruling: a relayed plan's path flags whose value is relative go again, made absolute, in plan's flag order,
    /// after the words as typed; a prefix and the `=` form resolve as in plan, and an absolute value adds nothing.
    #[test]
    fn a_relayed_plan_sends_its_relative_path_flags_again_made_absolute() {
        let scratch = Scratch::new("ctl-relay-plan-paths");
        let absolute = under(&scratch, "abs.json");
        let argv = ["plan", "--job", "a-1", "--settings", "alt.json", "--tmdb-s", "s.json", "--remembered=r.json",
                    "--tmdb-record", absolute.as_str(), "--evidence", "e"];
        let mut expected: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        expected.extend([
            "--evidence".to_string(), under(&scratch, "e"),
            "--settings".to_string(), under(&scratch, "alt.json"),
            "--tmdb-search".to_string(), under(&scratch, "s.json"),
            "--remembered".to_string(), under(&scratch, "r.json"),
        ]);
        assert_eq!(relayed_words(&argv, &scratch), (json!(expected), 5));
    }

    /// T42-R20: `--sessions`, a job's sessions.json, is a path of plan and of decide, so a relative one goes again made
    /// absolute, after the other path flags of each.
    #[test]
    fn a_relayed_plan_sends_its_relative_sessions_path_made_absolute() {
        let scratch = Scratch::new("ctl-relay-sessions");
        let argv = ["plan", "--job", "a-1", "--sessions", "s.json", "--again", "a.json"];
        let mut expected: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        expected.extend([
            "--again".to_string(), under(&scratch, "a.json"),
            "--sessions".to_string(), under(&scratch, "s.json"),
        ]);
        assert_eq!(relayed_words(&argv, &scratch), (json!(expected), 5));
        let argv = ["decide", "--job", "a-1", "--title", "t00-00800", "--sessions", "s.json", "--menu", "m"];
        let mut expected: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        expected.extend([
            "--menu".to_string(), under(&scratch, "m"),
            "--sessions".to_string(), under(&scratch, "s.json"),
        ]);
        assert_eq!(relayed_words(&argv, &scratch), (json!(expected), 5));
    }

    /// V10's ruling: decide's `--rec` and `--text` are paths too; `--selection` is not.
    #[test]
    fn a_relayed_decide_makes_rec_and_text_absolute_and_leaves_selection_alone() {
        let scratch = Scratch::new("ctl-relay-decide-paths");
        let argv = ["decide", "--job", "a-1", "--title", "t00-00800", "--rec", "other", "--text", "ocr", "--selection",
                    "eng"];
        let mut expected: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        expected.extend(["--rec".to_string(), under(&scratch, "other"), "--text".to_string(), under(&scratch, "ocr")]);
        assert_eq!(relayed_words(&argv, &scratch), (json!(expected), 5));
    }

    /// V10's ruling for decide's `--menu` (menu maps increment 3): a map folder or file is a path, so a relative one goes
    /// again made absolute, after decide's other path flags.
    #[test]
    fn a_relayed_decide_sends_a_relative_menu_path_made_absolute() {
        let scratch = Scratch::new("ctl-relay-decide-menu");
        let argv = ["decide", "--job", "a-1", "--title", "t00-00800", "--menu", "made-up-map", "--text", "ocr"];
        let mut expected: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        expected.extend([
            "--text".to_string(), under(&scratch, "ocr"),
            "--menu".to_string(), under(&scratch, "made-up-map"),
        ]);
        assert_eq!(relayed_words(&argv, &scratch), (json!(expected), 5));
    }

    /// V10 for retune (call 13): `--snapshot`, `--compare` and `--text` go again made absolute, in that order, after
    /// the words as typed; `--spec` follows, as `retune_spec` sends it (K7).
    #[test]
    fn a_relayed_retune_makes_snapshot_compare_and_text_absolute() {
        let scratch = Scratch::new("ctl-relay-retune-paths");
        let argv = ["retune", "--jobs", "--text", "ocr", "--snapshot", "snap.json", "--comp", "old.json", "--spec",
                    "spec.md"];
        let mut expected: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        expected.extend([
            "--snapshot".to_string(), under(&scratch, "snap.json"),
            "--compare".to_string(), under(&scratch, "old.json"),
            "--text".to_string(), under(&scratch, "ocr"),
            "--spec".to_string(), under(&scratch, "spec.md"),
        ]);
        assert_eq!(relayed_words(&argv, &scratch), (json!(expected), 5));
    }

    /// V10 for `--evidence` (G2; R4-commands-47, 48): each relative value, and each relative half of `DIR=TEXTDIR`
    /// split at the first `=`, is replaced where it stands, in every form retune reads (a prefix, the `=` form), so
    /// no folder is read twice; an absolute half stays.
    #[test]
    fn a_relayed_retune_replaces_each_relative_evidence_half_in_place() {
        let scratch = Scratch::new("ctl-relay-retune-evidence");
        let absolute = under(&scratch, "abs");
        let inline = format!("--evidence={absolute}=ocr2");
        let argv = ["retune", "--jobs", "--evidence", "clone", "--ev", "rec=ocr", inline.as_str(), "--spec", "spec.md"];
        let expected = json!([
            "retune", "--jobs", "--evidence", under(&scratch, "clone"), "--ev",
            format!("{}={}", under(&scratch, "rec"), under(&scratch, "ocr")),
            format!("--evidence={absolute}={}", under(&scratch, "ocr2")), "--spec", "spec.md", "--spec",
            under(&scratch, "spec.md"),
        ]);
        assert_eq!(relayed_words(&argv, &scratch), (expected, 5));
    }

    /// V10's ruling: the added words go before a `--`, so the child never reads them as positionals.
    #[test]
    fn the_absolute_flags_go_before_a_double_dash() {
        let scratch = Scratch::new("ctl-relay-dashes");
        let argv = ["plan", "--job", "a-1", "--settings", "alt.json", "--"];
        let absolute = under(&scratch, "alt.json");
        let expected = json!(["plan", "--job", "a-1", "--settings", "alt.json", "--settings", absolute, "--"]);
        assert_eq!(relayed_words(&argv, &scratch), (expected, 5));
        let argv = ["retune", "--jobs", "--compare", "old.json", "--spec", "spec.md", "--"];
        let expected = json!(["retune", "--jobs", "--compare", "old.json", "--spec", "spec.md", "--compare",
                              under(&scratch, "old.json"), "--spec", under(&scratch, "spec.md"), "--"]);
        assert_eq!(relayed_words(&argv, &scratch), (expected, 5));
    }

    /// V10's ruling: with no relative path nothing is added, and a flag with no value leaves the words as typed, so the
    /// child prints dev's own argument error.
    #[test]
    fn relayed_words_with_no_relative_path_or_a_flag_missing_its_value_go_unchanged() {
        let scratch = Scratch::new("ctl-relay-unchanged");
        let absolute = under(&scratch, "abs.json");
        let given: [&[&str]; 2] =
            [&["plan", "--job", "a-1", "--settings", absolute.as_str()], &["plan", "--job", "a-1", "--settings"]];
        for argv in given {
            assert_eq!(relayed_words(argv, &scratch), (json!(argv), 5), "{argv:?}");
        }
        let spec = under(&scratch, "spec.md");
        let given: [&[&str]; 2] = [
            &["retune", "--jobs", "--compare", absolute.as_str(), "--evidence", absolute.as_str(), "--spec",
              spec.as_str()],
            &["retune", "--jobs", "--spec", spec.as_str(), "--compare"],
        ];
        for argv in given {
            let mut expected: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
            expected.extend(["--spec".to_string(), spec.clone()]);
            assert_eq!(relayed_words(argv, &scratch), (json!(expected), 5), "{argv:?}");
        }
        // V10's residual: a drive-relative value stays drive-relative (Windows reads `D:alt.json` as relative to
        // drive D's own folder, and `Ctx::abs` gives it back unchanged).
        #[cfg(windows)]
        {
            let argv =
                ["retune", "--jobs", "--evidence", "D:clone", "--compare", "D:alt.json", "--spec", spec.as_str()];
            let expected = json!(["retune", "--jobs", "--evidence", "D:clone", "--compare", "D:alt.json", "--spec",
                                  spec, "--compare", "D:alt.json", "--spec", spec]);
            assert_eq!(relayed_words(&argv, &scratch), (expected, 5));
        }
    }

    #[test]
    fn a_refused_relayed_command_exits_2() {
        let scratch = Scratch::new("ctl-relay-refused");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(
            ipc,
            vec![SNAPSHOT.to_string()],
            Some(vec![error_line(Some(1), "a command is already running")]),
        );
        let (code, out, err) = call(&["plan", "--job", "a-1"], Some(&connector), b"", &scratch.0);
        finish(server, connector);
        assert_eq!((code, out.as_str(), err.as_str()), (2, "", "lazymkvctl: a command is already running\n"));
    }

    #[test]
    fn retune_jobs_sends_the_spec_path_made_absolute() {
        let scratch = Scratch::new("ctl-retune-spec");
        let (ipc, connector) = MemoryIpc::new();
        let server = peer(ipc, vec![SNAPSHOT.to_string()], Some(vec![reply_ok(Some(1), json!({"exit_code": 0}))]));
        let (code, _, err) = call(&["retune", "--jobs", "--spec", "spec.md"], Some(&connector), b"", &scratch.0);
        let request = request_of(&finish(server, connector));
        let absolute = scratch.0.join("spec.md").to_str().unwrap().to_string();
        assert_eq!(request["payload"]["words"], json!(["retune", "--jobs", "--spec", "spec.md", "--spec", absolute]));
        assert_eq!((code, err.as_str()), (0, ""));
    }

    #[cfg(windows)]
    #[test]
    fn ctl_status_over_a_test_pipe_prints_the_engines_reply() {
        use lazymkv_platform::security::test_name;
        use lazymkv_platform::win::{PipeConnector, PipeServer};
        use std::io::Read;
        let scratch = Scratch::new("ctl-pipe");
        let name = format!(r"\\.\pipe\{}", test_name("ctl"));
        let server = PipeServer::bind(&name).unwrap();
        let peer = thread::spawn(move || {
            let mut stream = server.accept().unwrap();
            writeln!(stream.writer, "{SNAPSHOT}").unwrap();
            let mut sent = Vec::new();
            stream.reader.read_to_end(&mut sent).unwrap();
            sent
        });
        let connector = PipeConnector::new(&name);
        let (code, out, err) = call(&["status"], Some(&connector), b"", &scratch.0);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "{\n \"jobs\": []\n}\n", ""));
        // status sends nothing (T28-c): the peer reads the end at once.
        assert_eq!(peer.join().unwrap(), Vec::<u8>::new());
    }

    #[cfg(windows)]
    #[test]
    fn ctl_status_with_no_engine_on_a_test_pipe_exits_4_saying_none_is_running() {
        use lazymkv_platform::security::test_name;
        use lazymkv_platform::win::PipeConnector;
        let scratch = Scratch::new("ctl-pipe-none");
        let connector = PipeConnector::new(&format!(r"\\.\pipe\{}", test_name("ctl-none")));
        let (code, out, err) = call(&["status"], Some(&connector), b"", &scratch.0);
        // The connector reads this machine's own data folder, whose last refusal would be a second line.
        assert_eq!((code, out.as_str(), err.lines().next()), (4, "", Some(NOT_RUNNING)));
    }
}
