//! The bound on the end of a killed tool (T35-R31). Windows ends a process only once its last thread has left the
//! system: a thread stuck in a write to a share that is gone can keep a killed process for as long as the PC runs. Its
//! wait then does not return, and its pipes stay open, so a read of them does not return either. The recorder
//! therefore waits and reads on threads of their own and gives up `Limits::kill_wait` after the kill. The threads are
//! left behind: each ends with the tool, or with the engine.

use std::io::{self, Read};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use lazymkv_platform::GuardedChild;

/// How often a wait of this module looks at the clock.
const TICK: Duration = Duration::from_millis(20);
/// How long `wait` waits at least. A killed tool may have ended while something it started holds its pipes open; the
/// clock has passed then, but the end is there to be seen.
const LEAST: Duration = Duration::from_secs(1);
/// The most one read of a pipe takes, in bytes, and how many reads wait for the recorder before the reading pauses.
const CHUNK: usize = 64 * 1024;
const CHUNKS: usize = 4;

/// When a run first asked for its tool's kill, and how long it waits for the tool's end from then on. The parts of a
/// run share one.
pub(crate) struct KillClock {
    asked: OnceLock<Instant>,
    within: Duration,
}

impl KillClock {
    pub(crate) fn new(within: Duration) -> Arc<KillClock> {
        Arc::new(KillClock { asked: OnceLock::new(), within })
    }

    /// Starts the clock at the first kill; a later call changes nothing.
    pub(crate) fn start(&self) {
        self.asked.get_or_init(Instant::now);
    }

    /// Whether the wait is over. It never is before a kill: a run that nobody ends lasts as long as its tool.
    pub(crate) fn passed(&self) -> bool {
        self.asked.get().is_some_and(|asked| asked.elapsed() >= self.within)
    }
}

/// A pipe of the tool, read on a thread of its own. It reads as the pipe does, and also ends once the clock has passed.
pub(crate) struct Piped {
    chunks: Receiver<io::Result<Vec<u8>>>,
    chunk: Vec<u8>,
    /// How much of `chunk` was read.
    taken: usize,
    clock: Arc<KillClock>,
}

impl Piped {
    /// Err is the system's refusal of the thread.
    pub(crate) fn new(pipe: Box<dyn Read + Send>, clock: &Arc<KillClock>) -> io::Result<Piped> {
        let (sent, chunks) = sync_channel(CHUNKS);
        thread::Builder::new().name("lazymkv-pipe".to_string()).spawn(move || pump(pipe, &sent))?;
        Ok(Piped { chunks, chunk: Vec::new(), taken: 0, clock: Arc::clone(clock) })
    }
}

/// Sends what `pipe` gives until its end. After an error, or once nobody reads any more, it goes on reading to the end
/// without sending, so that a full pipe never keeps the tool from ending.
fn pump(mut pipe: Box<dyn Read + Send>, sent: &SyncSender<io::Result<Vec<u8>>>) {
    let mut buffer = vec![0; CHUNK];
    loop {
        let chunk = match pipe.read(&mut buffer) {
            Ok(0) => return,
            Ok(read) => Ok(buffer[..read].to_vec()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => Err(error),
        };
        let failed = chunk.is_err();
        if sent.send(chunk).is_err() || failed {
            break;
        }
    }
    let _ = io::copy(&mut pipe, &mut io::sink());
}

impl Read for Piped {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        while self.taken == self.chunk.len() {
            // Asked before each chunk, so that a pipe something goes on writing to ends too.
            if self.clock.passed() {
                return Ok(0);
            }
            match self.chunks.recv_timeout(TICK) {
                Ok(chunk) => (self.chunk, self.taken) = (chunk?, 0),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(0),
            }
        }
        let read = (&self.chunk[self.taken..]).read(buffer)?;
        self.taken += read;
        Ok(read)
    }
}

/// How a tool's run came to its end.
pub(crate) enum Exit {
    /// The tool ended, with its exit code when it had one.
    Ended(Option<i32>),
    /// The tool was killed and had not ended when the clock had passed.
    LeftRunning,
}

/// A wait that failed, and the child to wait for again; None when the child is lost with the thread that had it.
pub(crate) type WaitFailed = (io::Error, Option<Box<dyn GuardedChild>>);

/// Waits for `child` on a thread of its own, until it ends or `clock` has passed.
pub(crate) fn wait(child: Box<dyn GuardedChild>, clock: &KillClock) -> Result<Exit, WaitFailed> {
    let (sent, got) = channel();
    let waiting = thread::Builder::new().name("lazymkv-wait".to_string()).spawn(move || {
        let mut child = child;
        let ended = match child.wait() {
            Ok(code) => {
                // Before the word of the end, so that a run that returned holds nothing of its tool.
                drop(child);
                Ok(code)
            }
            Err(error) => Err((error, Some(child))),
        };
        let _ = sent.send(ended);
    });
    waiting.map_err(|error| (error, None))?;
    let started = Instant::now();
    loop {
        match got.recv_timeout(TICK) {
            Ok(ended) => return ended.map(Exit::Ended),
            Err(RecvTimeoutError::Timeout) if clock.passed() && started.elapsed() >= LEAST => {
                return Ok(Exit::LeftRunning)
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err((io::Error::other("the wait for the tool panicked"), None))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_platform::fakes::kill_handle;
    use lazymkv_platform::KillHandle;

    /// A child whose wait gives `ends` after `after`.
    struct Child {
        after: Duration,
        ends: Option<io::Result<Option<i32>>>,
    }

    impl GuardedChild for Child {
        fn take_stdout(&mut self) -> Box<dyn Read + Send> {
            Box::new(io::empty())
        }

        fn take_stderr(&mut self) -> Box<dyn Read + Send> {
            Box::new(io::empty())
        }

        fn killer(&self) -> KillHandle {
            kill_handle(|| Ok(()))
        }

        fn wait(&mut self) -> io::Result<Option<i32>> {
            thread::sleep(self.after);
            self.ends.take().expect("waited for once")
        }
    }

    fn ending(after: Duration, ends: io::Result<Option<i32>>) -> Box<dyn GuardedChild> {
        Box::new(Child { after, ends: Some(ends) })
    }

    /// A clock whose wait is over.
    fn passed() -> Arc<KillClock> {
        let clock = KillClock::new(Duration::ZERO);
        clock.start();
        assert!(clock.passed());
        clock
    }

    #[test]
    fn the_clock_starts_at_the_first_kill() {
        let clock = KillClock::new(Duration::from_millis(100));
        thread::sleep(Duration::from_millis(150));
        assert!(!clock.passed(), "nobody asked for a kill");
        clock.start();
        assert!(!clock.passed());
        thread::sleep(Duration::from_millis(60));
        clock.start();
        thread::sleep(Duration::from_millis(60));
        assert!(clock.passed(), "a second kill does not start it again");
    }

    /// The tool ended at its kill, and only its pipes were held open until the clock had passed.
    #[test]
    fn a_tool_that_has_ended_is_seen_though_the_clock_has_passed() {
        assert!(matches!(wait(ending(Duration::from_millis(100), Ok(Some(1))), &passed()), Ok(Exit::Ended(Some(1)))));
        assert!(matches!(wait(ending(Duration::from_secs(30), Ok(None)), &passed()), Ok(Exit::LeftRunning)));
    }

    #[test]
    fn a_failed_wait_gives_the_child_back() {
        let clock = KillClock::new(Duration::ZERO);
        let Err((error, child)) = wait(ending(Duration::ZERO, Err(io::Error::other("no wait"))), &clock) else {
            panic!("the wait failed");
        };
        assert_eq!(error.to_string(), "no wait");
        assert!(child.is_some());
    }

    /// A pipe that gives its parts one by one.
    struct Parts(Vec<io::Result<Vec<u8>>>);

    impl Read for Parts {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            let part = self.0.remove(0)?;
            buffer[..part.len()].copy_from_slice(&part);
            Ok(part.len())
        }
    }

    #[test]
    fn a_pipe_reads_whole_and_its_error_comes_through() {
        let clock = KillClock::new(Duration::ZERO);
        let parts = (0..100u8).map(|n| Ok(vec![n; 3])).collect();
        let mut read = Vec::new();
        Piped::new(Box::new(Parts(parts)), &clock).unwrap().read_to_end(&mut read).unwrap();
        assert_eq!(read, (0..100u8).flat_map(|n| [n; 3]).collect::<Vec<_>>());

        let parts = vec![
            Ok(b"a".to_vec()),
            Err(io::ErrorKind::Interrupted.into()),
            Ok(b"b".to_vec()),
            Err(io::Error::other("no pipe")),
            Ok(b"c".to_vec()),
        ];
        let mut piped = Piped::new(Box::new(Parts(parts)), &clock).unwrap();
        let mut read = Vec::new();
        assert_eq!(piped.read_to_end(&mut read).unwrap_err().to_string(), "no pipe");
        assert_eq!(read, b"ab");
        assert_eq!(piped.read(&mut [0; 8]).unwrap(), 0, "what comes after the error is drained");
    }

    /// The pipe of a killed tool that something goes on writing to.
    struct Endless;

    impl Read for Endless {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            thread::sleep(Duration::from_millis(1));
            buffer[0] = b'x';
            Ok(1)
        }
    }

    #[test]
    fn a_pipe_that_never_ends_does_once_the_clock_has_passed() {
        let mut piped = Piped::new(Box::new(Endless), &passed()).unwrap();
        assert_eq!(piped.read(&mut [0; 8]).unwrap(), 0);
    }
}
