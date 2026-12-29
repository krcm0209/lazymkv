//! Looks at how far a piece of work is, while it runs.

use std::sync::mpsc::{channel, RecvTimeoutError};
use std::thread;
use std::time::Duration;

/// How often a step looks at how far its program is.
pub(crate) const LOOK_EVERY: Duration = Duration::from_secs(5);

/// Runs `work` on this thread and gives what it gives. Until it ends, another thread calls `look` each time `every`
/// has passed. That thread has ended when this function returns, and also when `work` panics, whose panic goes on.
pub(crate) fn while_looking<R>(every: Duration, look: &(dyn Fn() + Sync), work: impl FnOnce() -> R) -> R {
    let (running, ends) = channel::<()>();
    thread::scope(|scope| {
        scope.spawn(move || {
            while ends.recv_timeout(every) == Err(RecvTimeoutError::Timeout) {
                look();
            }
        });
        // It is dropped with this frame, however `work` ends, and that ends the other thread. In the frame outside it
        // would outlive a panic, and the scope would wait for ever.
        let _running = running;
        work()
    })
}

#[cfg(test)]
mod tests {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn it_looks_while_the_work_runs() {
        let looks = AtomicUsize::new(0);
        let (third, seen) = channel();
        let look = || {
            if looks.fetch_add(1, Ordering::SeqCst) == 2 {
                third.send(7).unwrap();
            }
        };
        // The bound is for a look that never comes; the work ends with the third.
        let work = || seen.recv_timeout(Duration::from_secs(60));
        assert_eq!(while_looking(Duration::from_millis(1), &look, work), Ok(7));
    }

    #[test]
    fn it_never_looks_after_the_work() {
        let looks = AtomicUsize::new(0);
        let look = || {
            looks.fetch_add(1, Ordering::SeqCst);
        };
        let hour = Duration::from_secs(3600);
        assert_eq!(while_looking(hour, &look, || 7), 7);
        assert_eq!(looks.load(Ordering::SeqCst), 0);
        // On a thread of its own, so that a look that goes on after a panic fails the test instead of holding it.
        let (send, ended) = channel();
        thread::spawn(move || {
            let looks = AtomicUsize::new(0);
            let look = || {
                looks.fetch_add(1, Ordering::SeqCst);
            };
            let broken = || while_looking::<()>(hour, &look, || panic!("the work broke"));
            let panicked = catch_unwind(AssertUnwindSafe(broken)).unwrap_err();
            let word = panicked.downcast_ref::<&str>().map(|word| word.to_string());
            let _ = send.send((word, looks.load(Ordering::SeqCst)));
        });
        let ended = ended.recv_timeout(Duration::from_secs(60)).expect("a panic of the work ends the looking");
        assert_eq!(ended, (Some("the work broke".to_string()), 0));
    }
}
