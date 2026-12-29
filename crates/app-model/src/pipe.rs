//! The threads around the engine's pipe (design part 6; Ruling SP-R1). They decide nothing: `link` does. The window's
//! thread asks for a connection, a request or an end, never waits, and hears what became of it through a function.

use std::io::{BufRead, Write};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use lazymkv_core::ipc::{Envelope, PROTOCOL_VERSION};
use lazymkv_core::VERSION;
use lazymkv_platform::{ConnectError, IpcConnector, IpcStream};
use serde_json::Value;

use crate::incoming::{incoming, Incoming};

/// What the pipe tells.
#[derive(Clone, Debug, PartialEq)]
pub enum PipeEvent {
    /// The connection that [`Pipe::connect`] asked for is open.
    Connected,
    /// It could not be opened.
    NoConnection(ConnectError),
    /// The engine sent a line.
    Came(Incoming),
    /// The connection ended, and not because of [`Pipe::disconnect`]. Told once.
    Lost,
}

/// The numbers of the app's requests. There is one source for all of them, so that an answer belongs to one request.
#[derive(Debug, Default)]
pub struct Ids(u64);

impl Ids {
    /// The first number is 1.
    pub fn new() -> Ids {
        Ids::default()
    }

    /// The next number.
    #[allow(clippy::should_implement_trait)] // a source of numbers, not a sequence to go through
    pub fn next(&mut self) -> u64 {
        self.0 += 1;
        self.0
    }
}

/// The app's end of the engine's pipe: at most one connection, and the threads that wait for it.
///
/// Dropping it ends the connection as [`Pipe::disconnect`] does.
pub struct Pipe {
    /// Only the threads take it, for the time of one look at the pipe.
    connector: Arc<Mutex<Box<dyn IpcConnector + Send>>>,
    present: Arc<Mutex<Present>>,
}

/// The present connection. It is locked only for moments, since the window's thread takes it too.
struct Present {
    /// Counts the calls of `connect` and `disconnect`. A thread that was started for an earlier one is silent.
    generation: u64,
    /// The lines for the thread that writes; None while no connection is open.
    outgoing: Option<Sender<String>>,
    tell: Box<dyn Fn(PipeEvent) + Send>,
}

impl Pipe {
    /// A pipe that is not connected. `tell` gets each event, on a thread of the pipe's or the caller's. It must neither
    /// wait nor call the pipe: it is meant to put the event into a channel.
    pub fn new(connector: Box<dyn IpcConnector + Send>, tell: impl Fn(PipeEvent) + Send + Clone + 'static) -> Pipe {
        let present = Present { generation: 0, outgoing: None, tell: Box::new(tell) };
        Pipe { connector: Arc::new(Mutex::new(connector)), present: Arc::new(Mutex::new(present)) }
    }

    /// Opens a new connection, in place of one that is there. [`PipeEvent::Connected`] or
    /// [`PipeEvent::NoConnection`] answers, unless `connect` or `disconnect` is called before that.
    pub fn connect(&self) {
        let generation = lock(&self.present).begin();
        let (connector, present) = (Arc::clone(&self.connector), Arc::clone(&self.present));
        let work = move || {
            let opened = lock(&connector).connect();
            match opened {
                Ok(stream) => talk(stream, generation, &present),
                Err(error) => {
                    lock(&present).tell_of(generation, PipeEvent::NoConnection(error));
                }
            }
        };
        if thread::Builder::new().name("lazymkv-pipe".into()).spawn(work).is_err() {
            lock(&self.present).tell_of(generation, NO_THREAD);
        }
    }

    /// Sends the request `kind` with the number `id`. While no connection is open it goes nowhere, and so does one
    /// that the engine does not take before the connection ends: [`PipeEvent::Lost`] is the only sign of both.
    pub fn send(&self, kind: &str, id: u64, payload: Value) {
        let envelope = Envelope { v: PROTOCOL_VERSION, kind: kind.to_string(), id: Some(id), payload };
        let line = serde_json::to_string(&envelope).expect("an envelope of JSON values serialises");
        if let Some(outgoing) = &lock(&self.present).outgoing {
            let _ = outgoing.send(line + "\n");
        }
    }

    /// Closes the connection, or gives up the one that is being opened. Nothing of it is told after this returns.
    ///
    /// It does not wait for the threads. The writing one writes what it was given and then closes the app's end, which
    /// on Windows also ends the read that the reading one sits in. While a write into a full pipe hangs, and with the
    /// pipe in memory, the reading one sits there until the engine says something or closes its end; it holds the old
    /// connection and nothing else. A thread that is still opening the pipe ends once it has an answer.
    pub fn disconnect(&self) {
        lock(&self.present).begin();
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        self.disconnect();
    }
}

/// Without a thread nobody can look at the pipe. The app tries again as for every pipe that does not take it.
const NO_THREAD: PipeEvent = PipeEvent::NoConnection(ConnectError::NoTransport);

impl Present {
    /// Ends the present connection, and gives the number of the next one.
    fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.outgoing = None;
        self.generation
    }

    /// Tells `event` of the connection `generation` if that is still the present one, which it gives back. The caller
    /// holds the lock while it is told, so nothing old can come after `connect` or `disconnect`.
    fn tell_of(&self, generation: u64, event: PipeEvent) -> bool {
        let present = self.generation == generation;
        if present {
            (self.tell)(event);
        }
        present
    }
}

/// Serves an open connection until it ends: gives its writer to a thread of its own, and reads.
fn talk(IpcStream { mut reader, writer }: IpcStream, generation: u64, present: &Mutex<Present>) {
    let (outgoing, lines) = channel();
    {
        let mut present = lock(present);
        if present.generation != generation {
            return;
        }
        let write = move || write_lines(writer, &lines);
        if thread::Builder::new().name("lazymkv-pipe-out".into()).spawn(write).is_err() {
            present.tell_of(generation, NO_THREAD);
            return;
        }
        present.outgoing = Some(outgoing);
        present.tell_of(generation, PipeEvent::Connected);
    }
    let mut line = Vec::new();
    // Bytes that are no text make a line that nothing can read; they do not end the connection.
    while matches!(reader.read_until(b'\n', &mut line), Ok(count) if count > 0) {
        let came = PipeEvent::Came(incoming(&String::from_utf8_lossy(&line), VERSION));
        if !lock(present).tell_of(generation, came) {
            return;
        }
        line.clear();
    }
    let mut present = lock(present);
    if present.tell_of(generation, PipeEvent::Lost) {
        present.outgoing = None;
    }
}

/// Writes each line as it comes, until the connection is given up or takes no more. A failed write is not told: the
/// thread that reads sees the end of the connection.
fn write_lines(mut writer: Box<dyn Write + Send>, lines: &Receiver<String>) {
    for line in lines {
        if writer.write_all(line.as_bytes()).and_then(|()| writer.flush()).is_err() {
            return;
        }
    }
}

/// Locks `mutex`, ignoring a poison a panicked thread left.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
