//! The bound on every share call (design part 9.3; T35-R16, T35-R17). `Bounded` wraps the share connector: `reach`
//! and `free_bytes` run on a thread of their own, and a call that has not answered within the limit counts as
//! unreachable. At most one call per root and kind is left waiting, so a share that never answers costs at most two
//! parked threads per root. `within` bounds the two listings a step's verdict rests on in the same way.

use std::collections::BTreeMap;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use crate::hush::hushed_alike;
use crate::{NoReach, Reach, ShareConnector};

/// The bound on every share call the engine makes, and on its two bounded listings (design part 9.3; T35-R16,
/// T35-R17). Def: T35-6. Use: T35-6.
pub const SHARE_CALL_LIMIT: Duration = Duration::from_secs(30);

/// Sentence 17, `<name> did not answer within <n> s`: `<n>` is whole seconds when `limit` is a whole number of
/// seconds, else seconds as a decimal without trailing zeros (ruling T35-E7). `Bounded` names a root with it, and the
/// bounded listings name a folder. Def: T35-6. Use: T35-6.
pub fn did_not_answer(name: &str, limit: Duration) -> String {
    format!("{name} did not answer within {} s", seconds_text(limit))
}

/// `duration` in seconds as the sentences that name a limit write it: whole seconds when it is a whole number of
/// seconds, else a decimal without trailing zeros, such as `30`, `0.3` or `1.118` (ruling T35-E7). Sentences 12 and 17
/// use it. Def: T35-6. Use: T35-6, T35-8.
pub fn seconds_text(duration: Duration) -> String {
    // Built from integers, so no float rounding shows: 9 digits of nanoseconds, trailing zeros trimmed.
    let nanos = duration.as_nanos();
    let (whole, rest) = (nanos / 1_000_000_000, nanos % 1_000_000_000);
    if rest == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{}", format!("{rest:09}").trim_end_matches('0'))
    }
}

/// `call`'s value, or None when it has not returned within `limit` (T35-R17). It runs on a thread of its own, which
/// is left to end by itself when the limit passes. A panic of `call` is this caller's panic, and hushed when this
/// caller is (`hushed`). None too when no thread could be started. Def: T35-6. Use: T35-6.
pub fn within<T: Send + 'static>(limit: Duration, call: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (sent, got) = channel();
    let call = hushed_alike(call);
    let worker = thread::Builder::new()
        .name("lazymkv-bounded".to_string())
        .spawn(move || {
            let _ = sent.send(call());
        })
        .ok()?;
    match got.recv_timeout(limit) {
        Ok(value) => Some(value),
        Err(RecvTimeoutError::Timeout) => None,
        // The thread dropped its sender without sending: `call` panicked.
        Err(RecvTimeoutError::Disconnected) => match worker.join() {
            Err(panicked) => panic::resume_unwind(panicked),
            Ok(()) => None,
        },
    }
}

/// The two calls `Bounded` bounds; each root has at most one of each running.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Reach,
    FreeBytes,
}

/// A call's answer. A `reach` that failed has the inner connector's reason beside it. An `io::Error` is not `Clone`, so
/// a failed `free_bytes` is kept as its kind and text. Of a call that panicked only that is kept.
#[derive(Clone)]
enum Answer {
    Reach(Reach, Option<NoReach>),
    FreeBytes(Result<u64, (io::ErrorKind, String)>),
    Panicked,
}

/// The panic of every caller whose call panicked. The call's own text can hold what it was given, so it is not
/// repeated.
const CALL_PANICKED: &str = "a call to a share failed inside lazymkv";

/// One running call: its answer once it came, and the condition its callers wait on.
type Pending = Arc<(Mutex<Option<Answer>>, Condvar)>;

/// The running calls, by root and kind.
type Running = Mutex<BTreeMap<(String, Kind), Pending>>;

/// Locks `mutex`, ignoring a poison: a panicked call leaves nothing half written here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A share connector whose `reach` and `free_bytes` answer within a limit (design part 9.3; T35-R16). Each call runs on
/// a thread of its own. No answer within the limit is `Reach::Unreachable` with sentence 17, or an `io::Error` of kind
/// `TimedOut` with the same text. While a call of one root and kind has not returned, another caller of it waits for
/// that call's answer, up to the limit, and starts none. The panic of a call is a panic of each caller that waits for
/// it, at once and with `CALL_PANICKED`. `volume`, `access` and `ask_again` go straight through, since none does any
/// input or output. `refusal` belongs to the last answer a caller of `reach` got: the inner connector's reason, or
/// `NoReach::NoAnswer` past the limit (the desktop app's engine part, task 9). `try_login` has the same limit, with
/// sentence 17 as its text past it, and is always a call of its own, since each login is another one (task 12). Def:
/// T35-6. Use: T35-6.
pub struct Bounded {
    inner: Arc<dyn ShareConnector>,
    limit: Duration,
    running: Arc<Running>,
    /// Why the last `reach` of a volume failed, by volume.
    refusals: Mutex<BTreeMap<String, NoReach>>,
}

impl Bounded {
    /// `inner`, each `reach` and `free_bytes` of it bounded by `limit` (T35-R16). The engine gives
    /// `SHARE_CALL_LIMIT`. Def: T35-6. Use: T35-6.
    pub fn new(inner: Arc<dyn ShareConnector>, limit: Duration) -> Bounded {
        Bounded { inner, limit, running: Arc::default(), refusals: Mutex::default() }
    }

    /// The volume of `root`, or `root` itself when it has none.
    fn volume_or_root(&self, root: &str) -> String {
        self.inner.volume(root).unwrap_or_else(|| root.to_string())
    }

    /// The answer of the running call of `root` and `kind`, started now when none runs; None when it has not come
    /// within the limit. Panics when the call did, so `Answer::Panicked` is never given.
    fn ask(&self, root: &str, kind: Kind) -> Option<Answer> {
        let pending = {
            let mut running = lock(&self.running);
            let key = (root.to_string(), kind);
            match running.get(&key) {
                Some(pending) => Arc::clone(pending),
                None => {
                    let pending = Pending::default();
                    running.insert(key.clone(), Arc::clone(&pending));
                    if let Err(error) = self.start(key.clone(), Arc::clone(&pending)) {
                        // No thread, so no call: the caller hears why, and the next caller tries again.
                        running.remove(&key);
                        *lock(&pending.0) = Some(unstarted(root, kind, &error));
                    }
                    pending
                }
            }
        };
        let (answer, answered) = &*pending;
        let waited = answered.wait_timeout_while(lock(answer), self.limit, |answer| answer.is_none());
        let (answer, _) = waited.unwrap_or_else(PoisonError::into_inner);
        let heard = answer.clone();
        drop(answer);
        assert!(!matches!(heard, Some(Answer::Panicked)), "{CALL_PANICKED}");
        heard
    }

    /// Starts the call of `key` on a thread of its own. The thread keeps the connector, so a call that returns after
    /// the engine stopped still has it; it keeps the running calls only weakly, so it holds nothing else alive. Its
    /// panic is hushed when the caller's would be.
    fn start(&self, key: (String, Kind), pending: Pending) -> io::Result<()> {
        let inner = Arc::clone(&self.inner);
        let running = Arc::downgrade(&self.running);
        thread::Builder::new().name("lazymkv-share-call".to_string()).spawn(hushed_alike(move || {
            let (root, kind) = &key;
            let asked = panic::catch_unwind(AssertUnwindSafe(|| match kind {
                Kind::Reach => match inner.reach(root) {
                    Reach::Reachable => Answer::Reach(Reach::Reachable, None),
                    unreachable => Answer::Reach(unreachable, inner.refusal(root)),
                },
                Kind::FreeBytes => {
                    Answer::FreeBytes(inner.free_bytes(root).map_err(|error| (error.kind(), error.to_string())))
                }
            }));
            // The call leaves the running calls before its answer is published: whoever asks after hearing that
            // answer starts a call of their own, and is never handed an answer from before they asked.
            if let Some(running) = running.upgrade() {
                ended(&running, &key, &pending);
            }
            let (slot, answered) = &*pending;
            *lock(slot) = Some(asked.unwrap_or(Answer::Panicked));
            answered.notify_all();
        }))?;
        Ok(())
    }
}

/// What a caller hears when no thread could be started for its call.
fn unstarted(root: &str, kind: Kind, error: &io::Error) -> Answer {
    let text = format!("{root} could not be asked: {error}");
    match kind {
        // The share was not asked, so there is no reason of its own.
        Kind::Reach => Answer::Reach(Reach::Unreachable(text), None),
        Kind::FreeBytes => Answer::FreeBytes(Err((io::ErrorKind::Other, text))),
    }
}

/// Removes a call from the running calls once it has returned or panicked, unless a later call has taken its place.
fn ended(running: &Running, key: &(String, Kind), call: &Pending) {
    let mut running = lock(running);
    if running.get(key).is_some_and(|pending| Arc::ptr_eq(pending, call)) {
        running.remove(key);
    }
}

impl ShareConnector for Bounded {
    fn reach(&self, root: &str) -> Reach {
        let (reach, why) = match self.ask(root, Kind::Reach) {
            Some(Answer::Reach(reach, why)) => (reach, why),
            _ => (Reach::Unreachable(did_not_answer(root, self.limit)), Some(NoReach::NoAnswer)),
        };
        let volume = self.volume_or_root(root);
        let mut refusals = lock(&self.refusals);
        match why {
            Some(why) => refusals.insert(volume, why),
            None => refusals.remove(&volume),
        };
        reach
    }

    fn free_bytes(&self, root: &str) -> io::Result<u64> {
        match self.ask(root, Kind::FreeBytes) {
            Some(Answer::FreeBytes(Ok(bytes))) => Ok(bytes),
            Some(Answer::FreeBytes(Err((kind, text)))) => Err(io::Error::new(kind, text)),
            _ => Err(io::Error::new(io::ErrorKind::TimedOut, did_not_answer(root, self.limit))),
        }
    }

    fn volume(&self, root: &str) -> Option<String> {
        self.inner.volume(root)
    }

    fn access(&self, root: &str) -> Option<&'static str> {
        self.inner.access(root)
    }

    fn refusal(&self, root: &str) -> Option<NoReach> {
        let volume = self.volume_or_root(root);
        lock(&self.refusals).get(&volume).copied()
    }

    fn ask_again(&self, root: &str) {
        self.inner.ask_again(root);
    }

    fn try_login(&self, share: &str, user: &str, secret_half: &str) -> Result<(), (NoReach, String)> {
        let (inner, asked) = (Arc::clone(&self.inner), share.to_string());
        let (user, secret_half) = (user.to_string(), secret_half.to_string());
        within(self.limit, move || inner.try_login(&asked, &user, &secret_half))
            .unwrap_or_else(|| Err((NoReach::NoAnswer, did_not_answer(share, self.limit))))
    }

    fn listing_limit(&self) -> Duration {
        self.limit
    }

    fn before_listing(&self, dir: &Path) {
        self.inner.before_listing(dir);
    }

    fn before_deleting(&self, dir: &Path) {
        self.inner.before_deleting(dir);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::fakes::FakeShares;
    use crate::hush::{hushed, is_hushed};
    use crate::testutil::ci_factor;

    const LIMIT: Duration = Duration::from_millis(200);

    fn bounded(shares: &Arc<FakeShares>) -> Bounded {
        Bounded::new(Arc::clone(shares) as _, LIMIT)
    }

    /// `bounded` with a limit that a call which answers keeps on a slow runner too, for tests that name no limit.
    fn bounded_for_ci(shares: &Arc<FakeShares>) -> Bounded {
        Bounded::new(Arc::clone(shares) as _, LIMIT * ci_factor())
    }

    #[test]
    fn a_call_that_answers_in_time_is_passed_through() {
        let shares = Arc::new(FakeShares::new());
        let bounded = bounded(&shares);
        shares.set_free("/s", 1_000);
        assert_eq!(bounded.reach("/s"), Reach::Reachable);
        assert_eq!(bounded.free_bytes("/s").unwrap(), 1_000);
        shares.set_reach("/s", Reach::Unreachable("cable out".into()));
        assert_eq!(bounded.reach("/s"), Reach::Unreachable("cable out".into()));
        let error = bounded.free_bytes("/s").unwrap_err();
        assert_eq!(error.to_string(), "cable out");
        assert_ne!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn a_call_that_never_returns_is_unreachable_after_the_limit() {
        let shares = Arc::new(FakeShares::new());
        let bounded = bounded(&shares);
        let _gate = shares.stall("/s");
        assert_eq!(bounded.reach("/s"), Reach::Unreachable("/s did not answer within 0.2 s".into()));
    }

    #[test]
    fn free_bytes_that_never_returns_is_a_timed_out_error() {
        let shares = Arc::new(FakeShares::new());
        let bounded = bounded(&shares);
        let _gate = shares.stall("/s");
        let error = bounded.free_bytes("/s").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert_eq!(error.to_string(), "/s did not answer within 0.2 s");
    }

    #[test]
    fn a_second_caller_waits_for_the_same_call_and_starts_no_other() {
        let shares = Arc::new(FakeShares::new());
        let bounded = Arc::new(bounded(&shares));
        let gate = shares.stall("/s");
        let callers: Vec<_> = (0..2)
            .map(|_| {
                let bounded = Arc::clone(&bounded);
                std::thread::spawn(move || bounded.reach("/s"))
            })
            .collect();
        for caller in callers {
            assert_eq!(caller.join().unwrap(), Reach::Unreachable("/s did not answer within 0.2 s".into()));
        }
        assert_eq!(shares.reaches("/s"), 1);
        // A third caller after both gave up still waits on the same call.
        assert_eq!(bounded.reach("/s"), Reach::Unreachable("/s did not answer within 0.2 s".into()));
        assert_eq!(shares.reaches("/s"), 1);
        drop(gate);
    }

    #[test]
    fn a_root_answers_again_once_its_slow_call_ended() {
        let shares = Arc::new(FakeShares::new());
        let bounded = bounded(&shares);
        let gate = shares.stall("/s");
        assert_eq!(bounded.reach("/s"), Reach::Unreachable("/s did not answer within 0.2 s".into()));
        gate.release();
        assert_eq!(bounded.reach("/s"), Reach::Reachable);
        // Once that call has ended, the next caller starts a call of its own.
        let deadline = Instant::now() + Duration::from_secs(5) * ci_factor();
        while shares.reaches("/s") < 2 && Instant::now() < deadline {
            assert_eq!(bounded.reach("/s"), Reach::Reachable);
        }
        assert!(shares.reaches("/s") >= 2, "no new call was started after the slow one ended");
    }

    /// T35-R16: a call that has returned leaves the running calls before its answer is heard, so whoever asks after
    /// that answer starts a call of their own and is never handed an answer from before they asked. The test holds the
    /// answer's slot, so the returned call cannot publish its answer: the root must be free all the same.
    #[test]
    fn a_root_is_free_for_a_new_call_before_its_answer_is_heard() {
        let shares = Arc::new(FakeShares::new());
        let wait = Duration::from_secs(5) * ci_factor();
        let bounded = Arc::new(Bounded::new(Arc::clone(&shares) as _, wait * 2));
        let gate = shares.stall("/s");
        let asking = Arc::clone(&bounded);
        let caller = std::thread::spawn(move || asking.reach("/s"));
        assert!(gate.wait_for_caller(wait));
        let key = ("/s".to_string(), Kind::Reach);
        let pending = Arc::clone(lock(&bounded.running).get(&key).expect("a running call"));
        let slot = lock(&pending.0);
        gate.release();
        let deadline = Instant::now() + wait;
        while !lock(&bounded.running).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let free = lock(&bounded.running).is_empty();
        drop(slot);
        let heard = caller.join().unwrap();
        assert!(free, "the call that returned was still among the running calls before its answer was heard");
        assert_eq!(heard, Reach::Reachable);
    }

    #[test]
    fn another_root_is_not_held_by_a_stalled_one() {
        let shares = Arc::new(FakeShares::new());
        let bounded = Arc::new(bounded(&shares));
        let gate = shares.stall("/s");
        let stalled = Arc::clone(&bounded);
        let caller = std::thread::spawn(move || stalled.reach("/s"));
        assert!(gate.wait_for_caller(Duration::from_secs(5) * ci_factor()));
        shares.set_free("/m", 7);
        assert_eq!(bounded.reach("/m"), Reach::Reachable);
        assert_eq!(bounded.free_bytes("/m").unwrap(), 7);
        // The free bytes of the stalled root are a call of their own kind, also held, and also bounded.
        assert_eq!(bounded.free_bytes("/s").unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(caller.join().unwrap(), Reach::Unreachable("/s did not answer within 0.2 s".into()));
    }

    /// The inner connector is asked again while a call of the same root still hangs.
    #[test]
    fn asking_again_goes_to_the_inner_connector_and_never_waits() {
        let shares = Arc::new(FakeShares::new());
        let wait = Duration::from_secs(5) * ci_factor();
        let bounded = Arc::new(Bounded::new(Arc::clone(&shares) as _, wait * 2));
        let gate = shares.stall("/s");
        let stalled = Arc::clone(&bounded);
        let caller = std::thread::spawn(move || stalled.reach("/s"));
        assert!(gate.wait_for_caller(wait));
        bounded.ask_again("/s");
        assert_eq!((shares.asked_again("/s"), shares.reaches("/s")), (1, 1));
        gate.release();
        assert_eq!(caller.join().unwrap(), Reach::Reachable);
    }

    #[test]
    fn volume_and_access_never_wait() {
        let shares = Arc::new(FakeShares::new());
        let bounded = Arc::new(bounded(&shares));
        shares.same_volume("/a", "/s");
        shares.set_access("/s", "local folder");
        let gate = shares.stall("/s");
        let stalled = Arc::clone(&bounded);
        let caller = std::thread::spawn(move || stalled.reach("/s"));
        assert!(gate.wait_for_caller(Duration::from_secs(5) * ci_factor()));
        assert_eq!(bounded.volume("/s"), Some("/a".to_string()));
        assert_eq!(bounded.access("/s"), Some("local folder"));
        caller.join().unwrap();
    }

    /// Every word of the inner connector comes through, for each folder of the share, and ends with the next answer.
    #[test]
    fn the_inner_connectors_reason_is_passed_through() {
        let shares = Arc::new(FakeShares::new());
        let bounded = bounded_for_ci(&shares);
        shares.same_volume("/s", "/s/other");
        assert_eq!(bounded.refusal("/s"), None);
        for why in [NoReach::NoAnswer, NoReach::NoShare, NoReach::AsksLogin, NoReach::LoginRefused,
            NoReach::LoginBlocked, NoReach::OtherLogin, NoReach::NoAccess, NoReach::Other] {
            shares.refuse("/s", why);
            assert!(matches!(bounded.reach("/s"), Reach::Unreachable(_)), "{why:?}");
            assert_eq!([bounded.refusal("/s"), bounded.refusal("/s/other")], [Some(why); 2]);
        }
        assert_eq!(bounded.refusal("/m"), None, "another volume was not asked");
        // A connector that does not say why, then one that got in.
        shares.set_reach("/s", Reach::Unreachable("cable out".into()));
        bounded.reach("/s");
        assert_eq!(bounded.refusal("/s"), None);
        shares.refuse("/s", NoReach::AsksLogin);
        bounded.reach("/s");
        shares.set_reach("/s", Reach::Reachable);
        assert_eq!((bounded.reach("/s"), bounded.refusal("/s")), (Reach::Reachable, None));
    }

    /// A call past its limit is no answer, whatever the inner connector said before, and `refusal` waits for no call.
    #[test]
    fn a_call_past_its_limit_is_no_answer_and_refusal_never_waits() {
        let shares = Arc::new(FakeShares::new());
        shares.refuse("/s", NoReach::LoginRefused);
        let bounded = Arc::new(bounded_for_ci(&shares));
        bounded.reach("/s");
        let gate = shares.stall("/s");
        let stalled = Arc::clone(&bounded);
        let caller = std::thread::spawn(move || stalled.reach("/s"));
        assert!(gate.wait_for_caller(Duration::from_secs(5) * ci_factor()));
        // The call still runs, so the answer before it stands.
        assert_eq!(bounded.refusal("/s"), Some(NoReach::LoginRefused));
        caller.join().unwrap();
        assert_eq!(bounded.refusal("/s"), Some(NoReach::NoAnswer));
        // The late answer of the slow call changes nothing until the share is asked again.
        gate.release();
        let deadline = Instant::now() + Duration::from_secs(5) * ci_factor();
        while !lock(&bounded.running).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(bounded.refusal("/s"), Some(NoReach::NoAnswer));
        bounded.reach("/s");
        assert_eq!(bounded.refusal("/s"), Some(NoReach::LoginRefused));
    }

    /// A call that panics ends at once for every caller that waits for it, in words that hold nothing of its own text.
    /// Then the root is free for a new call.
    #[test]
    fn a_call_that_panics_is_the_panic_of_every_caller() {
        let wait = Duration::from_secs(5) * ci_factor();
        for kind in [Kind::Reach, Kind::FreeBytes] {
            let shares = Arc::new(FakeShares::new());
            shares.panic_with_what_comes();
            // This test never sees the limit pass.
            let bounded = Arc::new(Bounded::new(Arc::clone(&shares) as _, Duration::from_secs(3600)));
            let (sent, got) = channel();
            let ask = || {
                let (bounded, sent) = (Arc::clone(&bounded), sent.clone());
                std::thread::spawn(move || {
                    let asked = panic::catch_unwind(AssertUnwindSafe(|| match kind {
                        Kind::Reach => drop(bounded.reach("/s")),
                        Kind::FreeBytes => drop(bounded.free_bytes("/s")),
                    }));
                    sent.send(asked.map_err(|panicked| match panicked.downcast_ref::<&str>() {
                        Some(text) => Some(text.to_string()),
                        None => panicked.downcast_ref::<String>().cloned(),
                    }))
                });
            };
            let failed = Ok(Err(Some("a call to a share failed inside lazymkv".to_string())));
            let gate = shares.stall("/s");
            ask();
            assert!(gate.wait_for_caller(wait), "{kind:?}");
            let pending = Arc::clone(lock(&bounded.running).get(&("/s".to_string(), kind)).expect("a running call"));
            let holders = Arc::strong_count(&pending);
            ask();
            let deadline = Instant::now() + wait;
            while Arc::strong_count(&pending) == holders && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(Arc::strong_count(&pending) > holders, "{kind:?}: the second caller did not join the call");
            gate.release();
            assert_eq!([got.recv_timeout(wait), got.recv_timeout(wait)], [failed.clone(), failed.clone()], "{kind:?}");
            let calls = || shares.reaches("/s") + shares.free_reads("/s");
            assert_eq!(calls(), 1, "{kind:?}");
            ask();
            assert_eq!((got.recv_timeout(wait), calls()), (failed, 2), "{kind:?}: the root was not free");
        }
    }

    /// A tried login has the inner connector's word and text, and past the limit those of `Bounded`. `refusal` is not
    /// about it.
    #[test]
    fn a_login_is_tried_within_the_limit() {
        let shares = Arc::new(FakeShares::new());
        let bounded = Arc::new(bounded_for_ci(&shares));
        shares.accept_login("/s", "someone", "right");
        assert_eq!(bounded.try_login("/s", "someone", "right"), Ok(()));
        let refused = |why: NoReach| Err((why, format!("the fake refused it: {why:?}")));
        assert_eq!(bounded.try_login("/s", "someone", "wrong"), refused(NoReach::LoginRefused));
        shares.refuse("/s", NoReach::OtherLogin);
        assert_eq!(bounded.try_login("/s", "someone", "right"), refused(NoReach::OtherLogin));
        assert_eq!(shares.logins(), 3);
        let gate = shares.stall("/s");
        let (sent, got) = channel();
        let asking = Arc::clone(&bounded);
        std::thread::spawn(move || sent.send(asking.try_login("/s", "someone", "right")));
        let answer = got.recv_timeout(Duration::from_secs(5) * ci_factor());
        gate.release();
        let late = did_not_answer("/s", bounded.listing_limit());
        assert_eq!(answer, Ok(Err((NoReach::NoAnswer, late))), "no answer came at the limit");
        assert_eq!(bounded.refusal("/s"), None);
    }

    /// A share call runs on a thread of its own, whose panic is hushed when its caller is.
    #[test]
    fn the_calls_of_a_hushed_caller_are_hushed_too() {
        /// Counts its calls and the hushed ones.
        #[derive(Default)]
        struct Listens(Mutex<(usize, usize)>);
        impl Listens {
            fn heard(&self) {
                let mut heard = lock(&self.0);
                *heard = (heard.0 + 1, heard.1 + usize::from(is_hushed()));
            }
        }
        impl ShareConnector for Listens {
            fn reach(&self, _: &str) -> Reach {
                self.heard();
                Reach::Reachable
            }
            fn free_bytes(&self, _: &str) -> io::Result<u64> {
                self.heard();
                Ok(0)
            }
            fn volume(&self, _: &str) -> Option<String> {
                None
            }
            fn try_login(&self, _: &str, _: &str, _: &str) -> Result<(), (NoReach, String)> {
                self.heard();
                Ok(())
            }
        }
        for (hush, count) in [(false, 0), (true, 4)] {
            let inner = Arc::new(Listens::default());
            let (bounded, late) = (Bounded::new(Arc::clone(&inner) as _, SHARE_CALL_LIMIT), Arc::clone(&inner));
            let calls = || {
                bounded.reach("/s");
                bounded.free_bytes("/s").unwrap();
                bounded.try_login("/s", "someone", "half").unwrap();
                within(SHARE_CALL_LIMIT, move || late.heard()).unwrap();
            };
            if hush { hushed(calls) } else { calls() }
            assert_eq!(*lock(&inner.0), (4, count), "{hush}");
        }
    }

    #[test]
    fn within_gives_the_value_or_none() {
        assert_eq!(within(LIMIT, || 7), Some(7));
        let (_hold, wait) = std::sync::mpsc::channel::<()>();
        assert_eq!(within(LIMIT, move || wait.recv().is_ok()), None);
    }

    #[test]
    fn the_limit_is_written_in_whole_or_decimal_seconds() {
        assert_eq!(did_not_answer("/s", SHARE_CALL_LIMIT), "/s did not answer within 30 s");
        assert_eq!(did_not_answer("/s", Duration::from_millis(300)), "/s did not answer within 0.3 s");
        assert_eq!(did_not_answer("/s", Duration::from_millis(1_500)), "/s did not answer within 1.5 s");
        assert_eq!(did_not_answer("/s", Duration::from_millis(1_118)), "/s did not answer within 1.118 s");
        assert_eq!(did_not_answer("/s", Duration::from_millis(1_128)), "/s did not answer within 1.128 s");
        assert_eq!(did_not_answer("/s", Duration::from_nanos(1)), "/s did not answer within 0.000000001 s");
        assert_eq!(did_not_answer("/s", Duration::ZERO), "/s did not answer within 0 s");
    }
}
