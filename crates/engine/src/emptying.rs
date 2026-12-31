//! The bounded deletion of a folder on the staging share (T35-R36). A share can answer every call and still hold one
//! file, such as the half-written one of a rip that was cut off, and a deletion of that file then never returns.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use lazymkv_platform::{did_not_answer, within, ShareConnector};

/// Why a folder was not deleted or emptied.
#[derive(Debug)]
pub(crate) enum Undeleted {
    /// The system's error, `NotFound` for a folder that is not there.
    Failed(io::Error),
    /// Nothing was deleted for the share limit: sentence 17 for the folder. The deletion goes on.
    Unanswered(String),
}

impl Undeleted {
    /// The sentence of the folder `dir`: `<dir>: <error>`, or the one that says that it did not answer.
    pub(crate) fn shown(&self, dir: &Path) -> String {
        match self {
            Undeleted::Failed(error) => format!("{}: {error}", dir.display()),
            Undeleted::Unanswered(message) => message.clone(),
        }
    }

    /// Whether there was no such folder.
    pub(crate) fn is_missing(&self) -> bool {
        matches!(self, Undeleted::Failed(error) if error.kind() == io::ErrorKind::NotFound)
    }
}

/// `dir` and all that is in it deleted, on a thread of its own; a link goes without what it points to. The call returns
/// once the deletion ended, or once nothing was deleted for `shares.listing_limit()`, so a folder of many files may
/// take longer than that in all. A deletion that was given up goes on and ends when the share lets go. There is one per
/// folder at a time: a call that finds one running waits for it, for the same limit, and starts none. So a step that
/// has emptied its folder never loses a new file to an old deletion. Def: T35-R36.
pub(crate) fn delete_folder(shares: &Arc<dyn ShareConnector>, dir: &Path) -> Result<(), Undeleted> {
    let limit = shares.listing_limit();
    let deletion = running(shares, dir).map_err(Undeleted::Failed)?;
    match deletion.ended_within(limit) {
        Some(Ok(())) => Ok(()),
        Some(Err((kind, text))) => Err(Undeleted::Failed(io::Error::new(kind, text))),
        None => Err(Undeleted::Unanswered(did_not_answer(&dir.display().to_string(), limit))),
    }
}

/// `dir` emptied, or made when absent, for a step that writes there next: `delete_folder`, then the folder made anew
/// within the same limit. Def: T35-R36.
pub(crate) fn empty_folder(shares: &Arc<dyn ShareConnector>, dir: &Path) -> Result<(), Undeleted> {
    match delete_folder(shares, dir) {
        Err(error) if error.is_missing() => {}
        deleted => deleted?,
    }
    let (made, limit) = (dir.to_path_buf(), shares.listing_limit());
    match within(limit, move || fs::create_dir_all(made)) {
        Some(made) => made.map_err(Undeleted::Failed),
        None => Err(Undeleted::Unanswered(did_not_answer(&dir.display().to_string(), limit))),
    }
}

/// The deletions that have not ended, by folder.
static RUNNING: Mutex<BTreeMap<PathBuf, Arc<Deletion>>> = Mutex::new(BTreeMap::new());

/// One deletion, and the condition that the calls which wait for it wait on.
#[derive(Default)]
struct Deletion {
    state: Mutex<Progress>,
    moved: Condvar,
}

/// How far a deletion is: how many entries it has tried, and its end. An `io::Error` is not `Clone`, so its kind and
/// text are kept.
#[derive(Default)]
struct Progress {
    tried: u64,
    ended: Option<Result<(), (io::ErrorKind, String)>>,
}

/// Locks `mutex`, ignoring a poison: nothing is left half written under one here.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The running deletion of `dir`, started now when there is none.
fn running(shares: &Arc<dyn ShareConnector>, dir: &Path) -> io::Result<Arc<Deletion>> {
    let mut all = lock(&RUNNING);
    if let Some(deletion) = all.get(dir) {
        return Ok(Arc::clone(deletion));
    }
    let deletion = Arc::new(Deletion::default());
    let (own, shares, at) = (Arc::clone(&deletion), Arc::clone(shares), dir.to_path_buf());
    thread::Builder::new().name("lazymkv-delete".to_string()).spawn(move || {
        let deleted = panic::catch_unwind(AssertUnwindSafe(|| {
            shares.before_deleting(&at);
            if fs::symlink_metadata(&at).is_ok_and(|found| found.is_dir()) {
                own.thin_out(&at);
            }
            fs::remove_dir_all(&at).map_err(|error| (error.kind(), error.to_string()))
        }));
        // It leaves the running ones before its end is told, so whoever hears of the end starts one of their own.
        lock(&RUNNING).remove(&at);
        let failed = || Err((io::ErrorKind::Other, "the deletion failed inside lazymkv".to_string()));
        own.change(|progress| progress.ended = Some(deleted.unwrap_or_else(|_| failed())));
    })?;
    all.insert(dir.to_path_buf(), Arc::clone(&deletion));
    Ok(deletion)
}

impl Deletion {
    fn change(&self, change: impl FnOnce(&mut Progress)) {
        change(&mut lock(&self.state));
        self.moved.notify_all();
    }

    /// Deletes what is in the folder `dir` one by one, so that a wait sees it move on. What cannot be deleted here is
    /// left for `remove_dir_all`, which says why.
    fn thin_out(&self, dir: &Path) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            // A link to a folder is no folder here.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                self.thin_out(&path);
            } else {
                let _ = fs::remove_file(&path);
            }
            self.change(|progress| progress.tried += 1);
        }
    }

    /// The deletion's end; None once it has tried nothing more for `limit`.
    fn ended_within(&self, limit: Duration) -> Option<Result<(), (io::ErrorKind, String)>> {
        let mut progress = lock(&self.state);
        loop {
            if let Some(ended) = &progress.ended {
                return Some(ended.clone());
            }
            let before = progress.tried;
            let stands = |progress: &mut Progress| progress.ended.is_none() && progress.tried == before;
            let waited = self.moved.wait_timeout_while(progress, limit, stands);
            let (now, passed) = waited.unwrap_or_else(PoisonError::into_inner);
            if passed.timed_out() {
                return None;
            }
            progress = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::FakeShares;
    use lazymkv_platform::Bounded;

    use super::*;
    use crate::testkit::ci_factor;

    const LIMIT: Duration = Duration::from_millis(100);

    /// A fake share with the limit `LIMIT`, and a folder on it that holds a file and a folder with another one.
    fn staged(s: &Scratch) -> (Arc<FakeShares>, Arc<dyn ShareConnector>, PathBuf) {
        let fake = Arc::new(FakeShares::new());
        let shares: Arc<dyn ShareConnector> = Arc::new(Bounded::new(Arc::clone(&fake) as _, LIMIT));
        let dir = s.0.join("backup");
        fs::create_dir_all(dir.join("BDMV")).unwrap();
        fs::write(dir.join("disc.inf"), b"old").unwrap();
        fs::write(dir.join("BDMV").join("index.bdmv"), b"old").unwrap();
        (fake, shares, dir)
    }

    /// `empty_folder` on a thread of its own, so a deletion that never returns fails the test and does not hang it.
    fn emptied(shares: &Arc<dyn ShareConnector>, dir: &Path) -> Result<(), Undeleted> {
        let (sent, got) = channel();
        let (shares, dir) = (Arc::clone(shares), dir.to_path_buf());
        thread::spawn(move || sent.send(empty_folder(&shares, &dir)));
        got.recv_timeout(Duration::from_secs(5) * ci_factor()).expect("the call did not return")
    }

    fn entries(dir: &Path) -> usize {
        fs::read_dir(dir).unwrap().count()
    }

    #[test]
    fn a_folder_is_emptied_and_a_missing_one_is_made() {
        let s = Scratch::new("emptying");
        let (_, shares, dir) = staged(&s);
        empty_folder(&shares, &dir).unwrap();
        assert_eq!(entries(&dir), 0);
        let missing = s.0.join("rip").join("t00-00800");
        empty_folder(&shares, &missing).unwrap();
        assert_eq!(entries(&missing), 0);
    }

    #[test]
    fn a_deleted_folder_is_gone_and_a_missing_one_is_not_found() {
        let s = Scratch::new("emptying-gone");
        let (_, shares, dir) = staged(&s);
        delete_folder(&shares, &dir).unwrap();
        assert!(!dir.exists());
        let Err(Undeleted::Failed(error)) = delete_folder(&shares, &dir) else {
            panic!("a missing folder was deleted");
        };
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    /// T35-R36: a deletion that the share holds is given up after the share limit. It goes on by itself, so the next
    /// call for the folder waits for it and starts no other one: nothing that a later step writes is deleted late.
    #[test]
    fn a_held_deletion_is_given_up_and_the_next_call_waits_for_it() {
        let s = Scratch::new("emptying-held");
        let (fake, shares, dir) = staged(&s);
        let gate = fake.stall_deletions(s.0.to_str().unwrap());
        for _ in 0..2 {
            let Err(Undeleted::Unanswered(message)) = emptied(&shares, &dir) else {
                panic!("a held deletion was not given up");
            };
            assert_eq!(message, format!("{} did not answer within 0.1 s", dir.display()));
            assert_eq!(fake.deletions(&dir), 1);
        }
        assert_eq!(entries(&dir), 2);
        gate.release();
        let end = std::time::Instant::now() + Duration::from_secs(5) * ci_factor();
        while emptied(&shares, &dir).is_err() {
            assert!(std::time::Instant::now() < end, "the folder was never emptied");
        }
        fs::write(dir.join("title.mkv"), b"new").unwrap();
        thread::sleep(LIMIT);
        assert_eq!(entries(&dir), 1, "the old deletion took the new file");
    }

    /// A folder of many files on a slow share is no held one: each deleted file starts the limit again.
    #[test]
    fn a_deletion_that_moves_on_is_waited_for_past_the_limit() {
        let deletion = Arc::new(Deletion::default());
        let slow = Arc::clone(&deletion);
        let limit = LIMIT * 5 * ci_factor();
        let deleting = thread::spawn(move || {
            for _ in 0..8 {
                thread::sleep(limit / 5);
                slow.change(|progress| progress.tried += 1);
            }
            slow.change(|progress| progress.ended = Some(Ok(())));
        });
        assert_eq!(deletion.ended_within(limit), Some(Ok(())));
        deleting.join().unwrap();
        assert_eq!(Deletion::default().ended_within(LIMIT), None);
    }

    /// The folder itself may be a link, which goes without what it points to.
    #[cfg(unix)]
    #[test]
    fn a_link_in_the_folders_place_is_not_followed() {
        let s = Scratch::new("emptying-link");
        let (_, shares, dir) = staged(&s);
        let link = s.0.join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        let inside = dir.join("inner");
        std::os::unix::fs::symlink(s.0.join("backup").join("BDMV"), &inside).unwrap();
        delete_folder(&shares, &link).unwrap();
        assert!(!link.exists());
        assert_eq!(entries(&dir), 3);
    }
}
