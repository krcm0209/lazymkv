//! A connection to the engine for a command that asks it more than one thing, or reads its snapshot: `keep`, `setup`,
//! and `review` and `discard`, which send each request over a connection of its own (`ask`).

use std::io::{BufRead, Write};

use lazymkv_core::ipc::{engine_version, read_reply, Envelope, Reply, Snapshot, PROTOCOL_VERSION};
use lazymkv_core::refusal::RefusalCode;
use lazymkv_core::settings::SettingsProblem;
use lazymkv_platform::{IpcConnector, IpcStream};
use serde_json::Value;

use crate::engine_cmds::{open, print_refusal, CLOSED};

/// The message of exit 4 for a line of the engine that is not a message; serde's text is left out, since it can quote
/// the line, which can hold the owner's subtitle lines.
pub(crate) const UNREADABLE_REPLY: &str = "the engine's reply could not be read";
/// The message of exit 4 for a snapshot that does not read, as from a later engine; serde's text is left out.
const UNREADABLE_SNAPSHOT: &str = "lazymkvctl: the engine's snapshot is not one this version of lazymkvctl reads";

/// The connection to the engine, and the id of the next request.
pub(crate) struct Peer {
    reader: Box<dyn BufRead + Send>,
    writer: Box<dyn Write + Send>,
    next_id: u64,
}

/// Why a request got no `ok`.
pub(crate) enum Failure {
    /// The connection closed, or a line could not be read: exit 4, with this text on standard error.
    Gone(String),
    /// The engine answered `error`: exit 1. `code` says what was wrong, where the engine has a code for it.
    Refused { message: String, problems: Vec<SettingsProblem>, code: Option<RefusalCode> },
}

impl Failure {
    /// Prints the failure on `err` as `engine_cmds` does and returns its exit code.
    pub(crate) fn report(self, err: &mut dyn Write) -> i32 {
        match self {
            Failure::Gone(message) => {
                let _ = writeln!(err, "{message}");
                4
            }
            Failure::Refused { message, problems, .. } => {
                print_refusal(err, &message, &problems);
                1
            }
        }
    }
}

/// Sends one request over a connection of its own and returns the `result` of the engine's `ok` to it. For a command
/// that waits for the user between two requests: the engine drops a client that does not read its pushes for some
/// minutes, as an answer may take, so no connection is held meanwhile.
pub(crate) fn ask(connector: Option<&dyn IpcConnector>, kind: &str, payload: Value) -> Result<Value, Failure> {
    Peer::connect(connector).map_err(Failure::Gone)?.ask(kind, payload)
}

impl Peer {
    /// Connects; Err is the message of exit 4 when there is no engine to reach.
    pub(crate) fn connect(connector: Option<&dyn IpcConnector>) -> Result<Peer, String> {
        let IpcStream { reader, writer } = open(connector)?;
        Ok(Peer { reader, writer, next_id: 1 })
    }

    /// Sends one request and returns the `result` of the engine's `ok` to it. Every other line is skipped: a push, and
    /// the reply to any other id.
    pub(crate) fn ask(&mut self, kind: &str, payload: Value) -> Result<Value, Failure> {
        let id = self.next_id;
        self.next_id += 1;
        let envelope = Envelope { v: PROTOCOL_VERSION, kind: kind.to_string(), id: Some(id), payload };
        let line = serde_json::to_string(&envelope).expect("an envelope of JSON values serialises");
        let sent = self
            .writer
            .write_all(line.as_bytes())
            .and_then(|()| self.writer.write_all(b"\n"))
            .and_then(|()| self.writer.flush());
        if sent.is_err() {
            return Err(Failure::Gone(CLOSED.to_string()));
        }
        loop {
            match self.read()? {
                Reply::Ok { id: Some(answered), result } if answered == id => return Ok(result),
                Reply::Error { id: Some(answered), message, problems, code, .. } if answered == id => {
                    return Err(Failure::Refused { message, problems, code });
                }
                _ => {}
            }
        }
    }

    /// The snapshot every connection starts with (design part 9.3). A line before it is skipped.
    pub(crate) fn snapshot(&mut self) -> Result<Snapshot, Failure> {
        let snapshot = serde_json::from_value(self.snapshot_payload()?);
        snapshot.map_err(|_| Failure::Gone(UNREADABLE_SNAPSHOT.to_string()))
    }

    /// The version that the snapshot names; None when it names none. Nothing else of it is read, so the snapshot of
    /// another version does no harm.
    pub(crate) fn engine_version(&mut self) -> Result<Option<String>, Failure> {
        Ok(engine_version(&self.snapshot_payload()?).map(str::to_string))
    }

    fn snapshot_payload(&mut self) -> Result<Value, Failure> {
        loop {
            match self.read()? {
                Reply::Push(envelope) if envelope.kind == "snapshot" => return Ok(envelope.payload),
                _ => {}
            }
        }
    }

    /// The engine's next line; Err when the connection closed or the line cannot be read.
    fn read(&mut self) -> Result<Reply, Failure> {
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => return Err(Failure::Gone(CLOSED.to_string())),
            Ok(_) => {}
            Err(error) => return Err(Failure::Gone(format!("lazymkvctl: {error}"))),
        }
        read_reply(line.trim_end()).map_err(|message| Failure::Gone(format!("lazymkvctl: {}", unreadable(&message))))
    }
}

/// `read_reply`'s refusal, as it may be printed: its protocol-version sentence stands, and any other is replaced, since
/// serde's text can quote the line.
fn unreadable(message: &str) -> &str {
    if message.starts_with("the engine speaks protocol version") {
        message
    } else {
        UNREADABLE_REPLY
    }
}
