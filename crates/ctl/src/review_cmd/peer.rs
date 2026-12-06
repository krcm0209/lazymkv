use std::io::{BufRead, Write};

use lazymkv_core::ipc::{read_reply, Envelope, Reply, PROTOCOL_VERSION};
use lazymkv_core::settings::SettingsProblem;
use lazymkv_platform::IpcStream;
use serde_json::Value;

use crate::engine_cmds::{open, print_refusal, CLOSED};

use super::UNREADABLE_REPLY;

/// The connection to the engine, and the id of the next request.
pub(super) struct Peer {
    reader: Box<dyn BufRead + Send>,
    writer: Box<dyn Write + Send>,
    next_id: u64,
}

/// Why a request got no `ok`.
pub(super) enum Failure {
    /// The connection closed, or a line could not be read: exit 4, with this text on standard error.
    Gone(String),
    /// The engine answered `error`: exit 1.
    Refused { message: String, problems: Vec<SettingsProblem> },
}

impl Failure {
    /// Prints the failure on `err` as `engine_cmds` does and returns its exit code.
    pub(super) fn report(self, err: &mut dyn Write) -> i32 {
        match self {
            Failure::Gone(message) => {
                let _ = writeln!(err, "{message}");
                4
            }
            Failure::Refused { message, problems } => {
                print_refusal(err, &message, &problems);
                1
            }
        }
    }
}

impl Peer {
    /// Connects; Err is the message of exit 4 when there is no engine to reach.
    pub(super) fn connect(connector: Option<&dyn lazymkv_platform::IpcConnector>) -> Result<Peer, &'static str> {
        let IpcStream { reader, writer } = open(connector)?;
        Ok(Peer { reader, writer, next_id: 1 })
    }

    /// Sends one request and returns the `result` of the engine's `ok` to it. Every other line is skipped: a push, and
    /// the reply to any other id.
    pub(super) fn ask(&mut self, kind: &str, payload: Value) -> Result<Value, Failure> {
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
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) => return Err(Failure::Gone(CLOSED.to_string())),
                Ok(_) => {}
                Err(error) => return Err(Failure::Gone(format!("lazymkvctl: {error}"))),
            }
            match read_reply(line.trim_end()) {
                Err(message) => return Err(Failure::Gone(format!("lazymkvctl: {}", unreadable(&message)))),
                Ok(Reply::Ok { id: Some(answered), result }) if answered == id => return Ok(result),
                Ok(Reply::Error { id: Some(answered), message, problems }) if answered == id => {
                    return Err(Failure::Refused { message, problems });
                }
                Ok(_) => {}
            }
        }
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
