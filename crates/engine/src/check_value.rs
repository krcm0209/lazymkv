//! A value that is only tried (the desktop app's engine part, task 12): a folder, a key, an address or a share's login
//! that somebody has typed and not saved yet, and one folder that is made for them. The answer is a row as the
//! self-test's. A tried value is stored nowhere, and no text of this module holds it but the answer to whoever sent
//! it, which names a folder.

use std::fs;
use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use lazymkv_clients::webhook_target;
use lazymkv_core::check_text::CheckCode;
use lazymkv_core::ipc::{share_credential, SelfTestCheck, Tried, SHARE_VALUE_SHAPE, WEBHOOK_SECRETS};
use lazymkv_core::settings::{configured_root, is_absolute_root, own_folder, OwnFolder, Settings};
use lazymkv_platform::shares::host_of;
use lazymkv_platform::{did_not_answer, hushed, hushed_alike, NoReach};
use lazymkv_tools::menu_run::places::real_path;

use crate::selftest::{
    check, folder_check, folder_row, in_folder, no_reach_word, no_write, root_check, still_wanted, token_check,
    tuning_root_check, tv_root_check, webhook_check, CheckEnv, Down, Place, CANCEL_LOOK,
};

/// The name of the row about a folder that is made.
pub(crate) const MADE_FOLDER: &str = "folder";
/// How many hexadecimal digits TMDb's short key has. Its long one has more than that, and dots.
const SHORT_KEY: usize = 32;

/// Which side ended a work under a limit, said once. The side that waits gives the work up, or the work has made what
/// it was asked for. Whichever comes first holds, so nobody hears "no answer" about a folder that then stays.
#[derive(Clone, Default)]
struct Settled(Arc<AtomicBool>);

impl Settled {
    /// Whether this call was the first.
    fn settle(&self) -> bool {
        !self.0.swap(true, Ordering::SeqCst)
    }

    fn is_settled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// The answer of `work`, a check of the value `name`. When it panics, only this fixed text is left of it, for the
/// answer and the log: the panic's own text can hold the value, so it is neither kept nor written to standard error.
/// Def: the desktop app's engine part, task 12. Use: the owner's checks.
pub(crate) fn caught(name: &str, work: impl FnOnce() -> SelfTestCheck) -> Result<SelfTestCheck, String> {
    hushed(|| panic::catch_unwind(AssertUnwindSafe(work)))
        .map_err(|_| format!("the check of {name} failed inside lazymkv"))
}

/// The row of a folder that will not do by its name alone: the full name of no folder, or one in one of lazymkv's `own`
/// or around one.
fn refused_by_name(env: &CheckEnv, own: &[String], name: &str, root: &str) -> Option<SelfTestCheck> {
    let row = |code: CheckCode, detail: String| Some(folder_row(env.shares.as_ref(), name, root, code, detail));
    if !is_absolute_root(root) {
        return row(CheckCode::NotAPath, format!("{root} is not the full name of a folder"));
    }
    match own_folder(root, own)? {
        OwnFolder::Inside(mine) => {
            row(CheckCode::InsideLazymkv, format!("{root} is inside lazymkv's own folder {mine}"))
        }
        OwnFolder::Holds(mine) => row(CheckCode::HoldsLazymkv, format!("{root} holds lazymkv's own folder {mine}")),
    }
}

/// The word and the detail of a folder whose real place is in one of lazymkv's `own` or around one: a link, a short
/// name or a drive letter made with `subst` can hide it. Each of `own` is asked for its real place too, since it can be
/// the one with the short name. None for a folder on a share and for one whose real place cannot be had, where the name
/// alone decides (SP-R5). It asks the disk, so it runs under a limit.
fn refused_by_place(own: &[String], root: &str) -> Option<(CheckCode, String)> {
    if host_of(root).is_some() {
        return None;
    }
    let real = |folder: &str| real_path(Path::new(folder)).ok().map(|place| place.display().to_string());
    let place = real(root)?;
    let own: Vec<String> = own.iter().map(|folder| real(folder).unwrap_or_else(|| folder.clone())).collect();
    let (code, where_it_is) = match own_folder(&place, &own)? {
        OwnFolder::Inside(mine) => (CheckCode::InsideLazymkv, format!("inside lazymkv's own folder {mine}")),
        OwnFolder::Holds(mine) => (CheckCode::HoldsLazymkv, format!("around lazymkv's own folder {mine}")),
    };
    Some((code, format!("{root} is really {place}, {where_it_is}")))
}

/// The problem that `settings` have with `root` as `name` and not without a folder there: folders that lie in each
/// other. So a folder that is saved already is judged as a new one is, and other values' problems are not its fault.
/// The settings are the engine's own, not other values that were tried.
fn overlap(settings: &Settings, name: &str, root: &str) -> Option<String> {
    let problems = |root: Option<&str>| {
        let mut changed = settings.clone();
        let folder = match name {
            "staging_root" => &mut changed.staging_root,
            "tuning_root" => &mut changed.tuning_root,
            "movies_root" => &mut changed.movies_root,
            _ => &mut changed.tv_root,
        };
        *folder = root.map(str::to_string);
        changed.validate()
    };
    let others = problems(None);
    problems(Some(root)).into_iter().find(|problem| !others.contains(problem)).map(|problem| problem.problem)
}

/// Makes the folder `path` when the one above it is there; one that is there already is fine. Err is the word and the
/// sentence of what is in the way. `given_up` is asked right before the folder is made, and `keep` right after: a call
/// that hung can come back when nobody waits any more, and then the new folder is taken away again.
fn make_one(
    path: &str,
    given_up: &dyn Fn() -> bool,
    keep: &dyn Fn() -> bool,
) -> Result<(), (CheckCode, String)> {
    let folder = Path::new(path);
    let denied = |error: &io::Error| error.kind() == io::ErrorKind::PermissionDenied;
    match fs::metadata(folder) {
        Ok(there) if there.is_dir() => return Ok(()),
        Ok(_) => return Err((CheckCode::Failed, format!("{path} is not a folder"))),
        Err(error) if denied(&error) => return Err((CheckCode::NoAccess, format!("{path}: {error}"))),
        Err(_) => {}
    }
    let above = folder.parent().unwrap_or(folder);
    let text = |why: &dyn std::fmt::Display| format!("{path} could not be made: {}: {why}", above.display());
    match fs::metadata(above) {
        Ok(there) if there.is_dir() => {}
        Ok(_) => return Err((CheckCode::Missing, text(&"not a folder"))),
        Err(error) if denied(&error) => return Err((CheckCode::NoAccess, text(&error))),
        Err(error) => return Err((CheckCode::Missing, text(&error))),
    }
    still_wanted(given_up)?;
    match fs::create_dir(folder) {
        Ok(()) if keep() => Ok(()),
        Ok(()) => {
            // `remove_dir` takes only an empty folder.
            let _ = fs::remove_dir(folder);
            Err((CheckCode::NoAnswer, "given up".to_string()))
        }
        // Somebody else made it in between.
        Err(_) if folder.is_dir() => Ok(()),
        Err(error) => Err((no_write(&error), format!("{path} could not be made: {error}"))),
    }
}

impl CheckEnv {
    /// The row `name` of the value `value`, which `is_checked_value` knows, tried and stored nowhere. `settings` are
    /// the engine's own, and `own` lazymkv's own folders, in which no folder of the settings may lie and which none may
    /// hold. No value is `NotSet`, and passes where the self-test lets it pass. A folder is judged by its name, then by
    /// the settings (`Overlaps`), then by its real place, then as the self-test judges it, in the folder itself; it is
    /// never made. A share's login is tried as typed, also when the share is open already. The whole of it has the
    /// shares' limit; past it the word is `NoAnswer`, with the computer that the value names. Def: the desktop app's
    /// engine part, task 12. Use: the same.
    pub(crate) fn check_value(
        &self,
        settings: &Settings,
        own: &[String],
        name: &str,
        value: &Tried,
    ) -> SelfTestCheck {
        let text = value.as_str();
        match name {
            "staging_root" | "tuning_root" | "movies_root" | "tv_root" => self.tried_folder(settings, own, name, text),
            "tmdb_token" => self.tried_key(text),
            _ if WEBHOOK_SECRETS.contains(&name) => self.tried_address(name, text),
            _ => self.tried_login(name, value),
        }
    }

    fn tried_folder(&self, settings: &Settings, own: &[String], name: &str, root: &str) -> SelfTestCheck {
        let (shares, secrets, folders) = (&self.shares, Arc::clone(&self.secrets), Arc::clone(&self.folders));
        let Some(root) = configured_root(Some(root)) else {
            let (evidence, secrets, down) = (settings.keep_tuning_evidence, secrets.as_ref(), &mut Down::new());
            return match name {
                "tuning_root" => tuning_root_check(None, evidence, shares, secrets, &folders, down, &self.cancel),
                "tv_root" => tv_root_check(None, shares, secrets, &folders, down, &self.cancel),
                _ => root_check(name, None, false, shares, secrets, &folders, down, &self.cancel),
            };
        };
        if let Some(refused) = refused_by_name(self, own, name, root) {
            return refused;
        }
        if let Some(problem) = overlap(settings, name, root) {
            return folder_row(shares.as_ref(), name, root, CheckCode::Overlaps, problem);
        }
        let silent = folder_row(shares.as_ref(), name, root, CheckCode::NoAnswer, self.no_answer_of(root));
        let (shares, own, name, root) = (Arc::clone(shares), own.to_vec(), name.to_string(), root.to_string());
        self.limited(silent, move |settled| {
            // Before `folder_check`, which writes a file into the folder.
            if let Some((code, detail)) = refused_by_place(&own, &root) {
                return folder_row(shares.as_ref(), &name, &root, code, detail);
            }
            let over = settled.clone();
            let over = move || over.is_settled();
            folder_check(&name, &root, Place::Tried, &shares, secrets.as_ref(), &folders, &mut Down::new(), over)
        })
    }

    fn tried_key(&self, key: &str) -> SelfTestCheck {
        const NAME: &str = "tmdb_token";
        let short = key.trim();
        if short.is_empty() {
            return token_check(self.http.as_ref(), None);
        }
        if short.len() == SHORT_KEY && short.chars().all(|digit| digit.is_ascii_hexdigit()) {
            let detail = "this is TMDb's API key; lazymkv needs the API read access token";
            return check(NAME, CheckCode::ShortKey, detail.to_string());
        }
        let (http, key) = (Arc::clone(&self.http), key.to_string());
        self.limited(check(NAME, CheckCode::NoAnswer, self.no_answer_of("TMDb")), move |_| {
            token_check(http.as_ref(), Some(&key))
        })
    }

    fn tried_address(&self, name: &str, address: &str) -> SelfTestCheck {
        if address.trim().is_empty() {
            return webhook_check(self.http.as_ref(), name, None);
        }
        let host = webhook_target(address).map(|target| target.host);
        let detail = self.no_answer_of(host.as_deref().unwrap_or(name));
        let silent = SelfTestCheck { host, ..check(name, CheckCode::NoAnswer, detail) };
        let (http, name, address) = (Arc::clone(&self.http), name.to_string(), address.to_string());
        self.limited(silent, move |_| webhook_check(http.as_ref(), &name, Some(&address)))
    }

    fn tried_login(&self, name: &str, login: &Tried) -> SelfTestCheck {
        let share = name.strip_prefix("share:").unwrap_or(name).to_string();
        let row = {
            let (name, host) = (name.to_string(), host_of(&share));
            move |code: CheckCode, detail: String| SelfTestCheck { host: host.clone(), ..check(&name, code, detail) }
        };
        if login.as_str().trim().is_empty() {
            return row(CheckCode::NotSet, "no name and password were given".to_string());
        }
        if share_credential(login.as_str()).is_err() {
            return row(CheckCode::Failed, SHARE_VALUE_SHAPE.to_string());
        }
        let silent = row(CheckCode::NoAnswer, self.no_answer_of(&share));
        let (shares, login) = (Arc::clone(&self.shares), login.clone());
        self.limited(silent, move |_| {
            let (user, password) = share_credential(login.as_str()).unwrap_or_default();
            match shares.try_login(&share, user, password) {
                Ok(()) => row(CheckCode::Ok, format!("{share} accepts this login")),
                Err((why, text)) => {
                    let said = match why {
                        NoReach::NoAnswer => format!("{share} does not answer"),
                        NoReach::NoShare => format!("nothing is shared as {share}"),
                        NoReach::AsksLogin | NoReach::LoginRefused | NoReach::LoginBlocked => {
                            format!("{share} refused this login")
                        }
                        NoReach::OtherLogin => format!("this session reaches the server of {share} as another user"),
                        NoReach::NoAccess => format!("{share} does not let this account in"),
                        NoReach::Other => format!("{share}: Windows could not use this login"),
                    };
                    row(no_reach_word(why), format!("{said}: {text}"))
                }
            }
        })
    }

    /// Makes the folder `path` when the one above it is there, and never deeper: the row `folder`. A folder that is
    /// there already is fine; nothing is made in one of lazymkv's `own`, by its name alone (SP-R5). It has the limit of
    /// `check_value`, and a call that comes back after it leaves no folder behind. Def: the desktop app's engine part,
    /// task 12. Use: the same.
    pub(crate) fn make_folder(&self, own: &[String], path: &str) -> SelfTestCheck {
        let Some(path) = configured_root(Some(path)) else {
            return check(MADE_FOLDER, CheckCode::NotSet, "no folder is named".to_string());
        };
        if let Some(refused) = refused_by_name(self, own, MADE_FOLDER, path) {
            return refused;
        }
        let silent = folder_row(self.shares.as_ref(), MADE_FOLDER, path, CheckCode::NoAnswer, self.no_answer_of(path));
        let (shares, folders, path) = (Arc::clone(&self.shares), Arc::clone(&self.folders), path.to_string());
        self.limited(silent, move |settled| {
            let (at, over, asked) = (path.clone(), settled.clone(), settled.clone());
            let (over, down) = (move || over.is_settled(), &mut Down::new());
            let made = in_folder(MADE_FOLDER, &path, &shares, &folders, down, over, move |given_up| {
                make_one(&at, given_up, &|| asked.settle())
            });
            match made {
                // From here on no late call can keep a folder.
                Err(refused) if settled.settle() => refused,
                // Also when the limit of the file calls passed just as the folder was made.
                _ => {
                    let detail = format!("{path} is there");
                    folder_row(shares.as_ref(), MADE_FOLDER, &path, CheckCode::Ok, detail)
                }
            }
        })
    }

    /// The detail of a row about `place`, which did not answer within the shares' limit.
    fn no_answer_of(&self, place: &str) -> String {
        did_not_answer(place, self.shares.listing_limit())
    }

    /// The row of `work`, on a thread of its own: `silent`, a row with the word `NoAnswer`, once the shares' limit has
    /// passed, and `Cancelled` once the check's cancel token is raised, which the engine's stop does. Then the work is
    /// `settled` as given up: it goes on by itself, and must ask before each change. A work that settled first, since
    /// it has made what it was asked for, is waited for: it has nothing left to do. A panic of `work` is this
    /// caller's, and hushed when this caller is.
    fn limited(
        &self,
        silent: SelfTestCheck,
        work: impl FnOnce(&Settled) -> SelfTestCheck + Send + 'static,
    ) -> SelfTestCheck {
        let end = Instant::now() + self.shares.listing_limit();
        let (settled, (sent, got)) = (Settled::default(), channel());
        let asked = settled.clone();
        let started = thread::Builder::new().name("lazymkv-tried".to_string()).spawn(hushed_alike(move || {
            let _ = sent.send(work(&asked));
        }));
        let worker = match started {
            Ok(worker) => worker,
            Err(error) => {
                let detail = format!("the check could not start: {error}");
                return SelfTestCheck { code: CheckCode::Failed, detail, ..silent };
            }
        };
        let row = loop {
            let left = end.saturating_duration_since(Instant::now());
            match got.recv_timeout(left.min(CANCEL_LOOK)) {
                Ok(row) => break Some(row),
                Err(RecvTimeoutError::Disconnected) => break None,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let cancelled = self.cancel.is_cancelled();
            if !cancelled && !left.is_zero() {
                continue;
            }
            if !settled.settle() {
                break got.recv().ok();
            }
            if cancelled {
                let detail = "the check was cancelled before it had an answer".to_string();
                return SelfTestCheck { code: CheckCode::Cancelled, detail, ..silent };
            }
            return silent;
        };
        row.unwrap_or_else(|| match worker.join() {
            Err(panicked) => panic::resume_unwind(panicked),
            Ok(()) => silent,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender};
    use std::time::Duration;

    use super::*;
    use crate::selftest::tests::fake_env;
    use crate::testkit::ci_factor;
    use lazymkv_core::ipc::SelfTest;
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::{FakeShares, StallGate};
    use lazymkv_platform::{Reach, ShareConnector};
    use lazymkv_tools::CancelToken;

    /// Longer than any test may take.
    const NEVER: Duration = Duration::from_secs(3600);

    /// Fake shares with a limit of their own for a whole check. No call of theirs is bounded, so only that limit or the
    /// check's cancel token ends a wait.
    struct Limited(Arc<FakeShares>, Duration);

    impl ShareConnector for Limited {
        fn reach(&self, root: &str) -> Reach {
            self.0.reach(root)
        }
        fn free_bytes(&self, root: &str) -> io::Result<u64> {
            self.0.free_bytes(root)
        }
        fn volume(&self, root: &str) -> Option<String> {
            self.0.volume(root)
        }
        fn refusal(&self, root: &str) -> Option<NoReach> {
            self.0.refusal(root)
        }
        fn try_login(&self, share: &str, user: &str, secret_half: &str) -> Result<(), (NoReach, String)> {
            self.0.try_login(share, user, secret_half)
        }
        fn listing_limit(&self) -> Duration {
            self.1
        }
        fn before_listing(&self, dir: &Path) {
            self.0.before_listing(dir);
        }
    }

    fn env_of(s: &Scratch, shares: &Arc<FakeShares>, limit: Duration) -> CheckEnv {
        CheckEnv { shares: Arc::new(Limited(Arc::clone(shares), limit)), ..fake_env(&s.0) }
    }

    /// Waits until no thread of a check holds its shares any more, so that nothing can change after it.
    fn wait_for_the_late_threads(env: &CheckEnv) {
        let deadline = Instant::now() + Duration::from_secs(20) * ci_factor();
        while Arc::strong_count(&env.shares) > 1 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(Arc::strong_count(&env.shares), 1, "a thread of the check did not end");
    }

    /// The two calls that can hang: the share's answer, and the file calls behind it.
    type Stall = fn(&FakeShares, &str) -> StallGate;
    const STALLS: [Stall; 2] = [|shares, root| shares.stall(root), |shares, root| shares.stall_listings(root)];

    /// A folder or a small file that appears after "no answer" is a fault: a call that hung comes back when the check
    /// was given up, by its limit or by the engine's stop, and then it changes nothing. A small file that was written
    /// and taken away again would have taken the one of an earlier check with it.
    #[test]
    fn a_given_up_work_changes_nothing_later() {
        for (n, stall) in STALLS.into_iter().enumerate() {
            for stopped in [false, true] {
                let s = Scratch::new("given-up-value");
                let (films, new) = (s.0.join("films"), s.0.join("new"));
                fs::create_dir(&films).unwrap();
                let earlier = films.join("lazymkv-selftest.probe");
                fs::write(&earlier, "kept").unwrap();
                let shares = Arc::new(FakeShares::new());
                let limit = if stopped { NEVER } else { Duration::from_millis(200) };
                let env = env_of(&s, &shares, limit);
                let gates = [&films, &new].map(|folder| Arc::new(stall(&shares, folder.to_str().unwrap())));
                let wait = |gate: &Arc<StallGate>, work: &dyn Fn(&CheckEnv) -> SelfTestCheck| {
                    let cancel = CancelToken::default();
                    let (gate, token) = (Arc::clone(gate), cancel.clone());
                    let stop = thread::spawn(move || {
                        assert!(gate.wait_for_caller(Duration::from_secs(20) * ci_factor()), "nothing was asked");
                        if stopped {
                            token.cancel();
                        }
                    });
                    let row = work(&CheckEnv { cancel, ..env.clone() });
                    stop.join().unwrap();
                    let word = if stopped { CheckCode::Cancelled } else { CheckCode::NoAnswer };
                    assert_eq!((row.code, row.ok), (word, false), "{n} {stopped}: {}", row.detail);
                };
                let tried = Tried::new(films.to_str().unwrap());
                wait(&gates[0], &|env| env.check_value(&Settings::default(), &[], "movies_root", &tried));
                wait(&gates[1], &|env| env.make_folder(&[], new.to_str().unwrap()));
                gates.iter().for_each(|gate| gate.release());
                wait_for_the_late_threads(&env);
                assert!(!new.exists(), "{n} {stopped}: the folder appeared after the answer");
                let still = fs::read_to_string(&earlier).ok();
                assert_eq!(still.as_deref(), Some("kept"), "{n} {stopped}: a file was written");
                assert_eq!(fs::read_dir(&films).unwrap().count(), 1, "{n} {stopped}: a file was left");
            }
        }
    }

    /// The engine's stop during a self-test at whose folder a call hangs: the rows do not wait for it, those that were
    /// done keep their words, and what comes back late makes nothing.
    #[test]
    fn a_stopped_selftest_leaves_a_folder_that_hangs_alone() {
        for (n, stall) in STALLS.into_iter().enumerate() {
            for names in [&[][..], &["tv_root", "movies_root"]] {
                let s = Scratch::new("stopped-selftest");
                let [work, films, shows] = ["work", "films", "shows"].map(|name| s.0.join(name));
                fs::create_dir(&films).unwrap();
                fs::create_dir(&shows).unwrap();
                let [staging_root, movies_root, tv_root] =
                    [&work, &films, &shows].map(|folder| Some(folder.display().to_string()));
                let settings = Settings { staging_root, movies_root, tv_root, ..Settings::default() };
                let shares = Arc::new(FakeShares::new());
                let env = env_of(&s, &shares, NEVER);
                let gate = stall(&shares, films.to_str().unwrap());
                let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
                let looked = || {
                    let (env, settings, names) = (env.clone(), settings.clone(), names.clone());
                    aside(move || env.selftest(&settings, false, &|| {}, &names, &SelfTest::default()).checks)
                };
                let said = |rows: &[SelfTestCheck], name: &str| {
                    rows.iter().find(|row| row.name == name).map(|row| (row.code, row.detail.clone()))
                };
                let stopped = |before: &str| {
                    Some((CheckCode::Cancelled, format!("the self-test was cancelled before {before}")))
                };
                let rows = looked();
                assert!(gate.wait_for_caller(long()), "{n} {names:?}: nothing was asked");
                env.cancel.cancel();
                let rows = rows.recv_timeout(long()).expect("the self-test waited for the folder");
                assert_eq!(said(&rows, "movies_root"), stopped("the folder answered"), "{n} {names:?}");
                assert_eq!(said(&rows, "tv_root"), stopped("this check ran"), "{n} {names:?}");
                let done = names.is_empty().then_some(CheckCode::Ok);
                assert_eq!(said(&rows, "staging_root").map(|(code, _)| code), done, "{n} {names:?}");
                gate.release();
                wait_for_the_late_threads(&env);
                for folder in [&films, &shows] {
                    assert_eq!(fs::read_dir(folder).unwrap().count(), 0, "{n} {names:?}: {}", folder.display());
                }
                assert_eq!(shares.reaches(shows.to_str().unwrap()), 0, "{n} {names:?}: the next row was begun late");
                // Stopped before it began, it asks no share at all.
                let asked = shares.reaches(films.to_str().unwrap());
                let rows = looked().recv_timeout(long()).expect("the self-test did not end");
                for name in ["movies_root", "tv_root"] {
                    assert_eq!(said(&rows, name), stopped("this check ran"), "{n} {names:?}");
                }
                assert_eq!(shares.reaches(films.to_str().unwrap()), asked, "{n} {names:?}");
            }
        }
    }

    /// How long a test waits for something that comes.
    fn long() -> Duration {
        Duration::from_secs(20) * ci_factor()
    }

    /// Waits until `there` gives something.
    fn until<T>(what: &str, there: impl Fn() -> Option<T>) -> T {
        let deadline = Instant::now() + long();
        loop {
            if let Some(found) = there() {
                return found;
            }
            assert!(Instant::now() < deadline, "{what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// `work` on a thread of its own, and where its answer comes.
    fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
        let (sent, got) = channel();
        thread::spawn(move || sent.send(work()));
        got
    }

    /// A `make_folder` of `path` that is given up while the disk's call hangs: the folder is made, but the call does
    /// not come back until something is sent. Then the answer of the whole work comes.
    fn hanging_make(env: &CheckEnv, path: &Path) -> (Sender<()>, Receiver<Result<(), SelfTestCheck>>) {
        let ((made, is_made), (let_go, held)) = (channel(), channel());
        let (env, path, given_up) = (env.clone(), path.display().to_string(), Settled::default());
        let (over, asked) = (given_up.clone(), given_up.clone());
        let answer = aside(move || {
            let (at, down) = (path.clone(), &mut Down::new());
            let over = move || over.is_settled();
            in_folder(MADE_FOLDER, &path, &env.shares, &env.folders, down, over, move |given_up| {
                make_one(&at, given_up, &|| {
                    made.send(()).unwrap();
                    held.recv_timeout(long()).unwrap();
                    asked.settle()
                })
            })
        });
        is_made.recv_timeout(long()).expect("the folder was not made");
        assert!(given_up.settle());
        (let_go, answer)
    }

    /// The first try hangs, its user hears "no answer" and asks again. The late end of the first must not take the
    /// folder of the second away.
    #[test]
    fn a_folder_that_is_asked_for_again_stays() {
        let s = Scratch::new("asked-again");
        let env = env_of(&s, &Arc::new(FakeShares::new()), NEVER);
        let new = s.0.join("new");
        let (let_go, first) = hanging_make(&env, &new);
        let (again, path) = (env.clone(), format!("{}/", new.display()));
        let second = aside(move || again.make_folder(&[], &path));
        // The second waits for the first, or else it has its answer already.
        let early = until("the second did nothing", || match second.try_recv() {
            Ok(row) => Some(Some(row)),
            Err(_) => (env.folders.len() == 2).then_some(None),
        });
        let_go.send(()).unwrap();
        assert!(first.recv_timeout(long()).unwrap().is_err(), "the first was given up");
        let row = early.unwrap_or_else(|| second.recv_timeout(long()).unwrap());
        assert_eq!((row.code, row.ok), (CheckCode::Ok, true), "{}", row.detail);
        assert!(new.is_dir(), "the first took the folder away");
        assert_eq!(env.folders.len(), 0, "a folder's name was kept");
    }

    /// The small file has the same name in every check. One that was given up between its write and its rename takes
    /// its file away when it comes back, which must not be the file of a newer check.
    #[test]
    fn a_late_check_leaves_the_file_of_a_newer_one() {
        let s = Scratch::new("late-check");
        let env = env_of(&s, &Arc::new(FakeShares::new()), NEVER);
        let films = s.0.join("films");
        fs::create_dir(&films).unwrap();
        let small = films.join("lazymkv-selftest.probe");
        let tried = |over: Box<dyn Fn() -> bool + Send>| {
            let (env, root) = (env.clone(), films.display().to_string());
            aside(move || {
                let (shares, secrets, down) = (&env.shares, env.secrets.as_ref(), &mut Down::new());
                folder_check("movies_root", &root, Place::Tried, shares, secrets, &env.folders, down, over)
            })
        };
        let ((written, is_written), (let_go, held)) = (channel(), channel::<()>());
        let file = small.clone();
        let first = tried(Box::new(move || {
            let between = file.exists();
            if between {
                // So the newer check knows its own file from this one.
                fs::write(&file, "of the first").unwrap();
                written.send(()).unwrap();
                held.recv_timeout(long()).unwrap();
            }
            between
        }));
        is_written.recv_timeout(long()).expect("the first wrote nothing");
        let ((begun, has_begun), (over, is_over)) = (channel(), channel::<()>());
        let file = small.clone();
        let second = tried(Box::new(move || {
            // Between its own write and its rename, the newer check waits until the first has ended.
            if fs::read_to_string(&file).is_ok_and(|text| text != "of the first") {
                begun.send(()).unwrap();
                is_over.recv_timeout(long()).unwrap();
            }
            false
        }));
        until("the second did nothing", || (has_begun.try_recv().is_ok() || env.folders.len() == 2).then_some(()));
        let_go.send(()).unwrap();
        assert_eq!(first.recv_timeout(long()).unwrap().code, CheckCode::NoAnswer);
        // It waits no more when its file was taken before it looked.
        let _ = over.send(());
        let row = second.recv_timeout(long()).unwrap();
        assert_eq!((row.code, row.ok), (CheckCode::Ok, true), "{}", row.detail);
        assert_eq!(fs::read_dir(&films).unwrap().count(), 0, "a file was left");
        assert_eq!(env.folders.len(), 0, "a folder's name was kept");
    }

    /// Whoever asks for a folder that hangs hears "no answer" at their own limit. A check of another folder does not
    /// wait.
    #[test]
    fn a_folder_that_hangs_holds_up_no_other() {
        let s = Scratch::new("hangs-alone");
        let shares = Arc::new(FakeShares::new());
        let env = env_of(&s, &shares, NEVER);
        let hurried = CheckEnv { folders: Arc::clone(&env.folders), ..env_of(&s, &shares, Duration::from_millis(200)) };
        let (new, other) = (s.0.join("new"), s.0.join("other"));
        let (let_go, first) = hanging_make(&env, &new);
        let (elsewhere, path) = (env.clone(), other.display().to_string());
        let row = aside(move || elsewhere.make_folder(&[], &path)).recv_timeout(long());
        assert_eq!(row.map(|row| row.code), Ok(CheckCode::Ok), "another folder waited");
        assert_eq!(hurried.make_folder(&[], new.to_str().unwrap()).code, CheckCode::NoAnswer);
        let_go.send(()).unwrap();
        first.recv_timeout(long()).unwrap().unwrap_err();
        wait_for_the_late_threads(&hurried);
        assert!(!new.exists() && other.is_dir(), "a folder that nobody was told of is there");
        assert_eq!(env.folders.len(), 0, "a folder's name was kept");
    }

    /// The folder is made and the check is stopped at that very moment: the answer says that it is there.
    #[test]
    fn a_work_that_is_done_is_not_given_up_any_more() {
        let s = Scratch::new("settled");
        let env = env_of(&s, &Arc::new(FakeShares::new()), NEVER);
        let cancel = env.cancel.clone();
        let silent = check("folder", CheckCode::NoAnswer, String::new());
        let row = env.limited(silent, move |settled| {
            assert!(settled.settle());
            cancel.cancel();
            // Long enough for the side that waits to look at the token.
            thread::sleep(CANCEL_LOOK * 4);
            check("folder", CheckCode::Ok, "made".to_string())
        });
        assert_eq!((row.code, row.detail.as_str()), (CheckCode::Ok, "made"));
    }

    #[test]
    fn a_folder_is_made_once_kept_and_never_after_it_was_given_up() {
        let s = Scratch::new("make-one");
        let new = s.0.join("new");
        let path = new.to_str().unwrap();
        let (wanted, given_up) = (|| false, || true);
        let word = |made: Result<(), (CheckCode, String)>| made.map_err(|(code, _)| code);
        assert_eq!(word(make_one(path, &given_up, &|| true)), Err(CheckCode::NoAnswer));
        assert!(!new.exists(), "it was made after it was given up");
        assert_eq!(word(make_one(path, &wanted, &|| false)), Err(CheckCode::NoAnswer));
        assert!(!new.exists(), "it was given up while it was made, and it stayed");
        assert_eq!(word(make_one(path, &wanted, &|| true)), Ok(()));
        assert!(new.is_dir());
        // A folder that was there before is never taken away.
        assert_eq!(word(make_one(path, &given_up, &|| false)), Ok(()));
        assert!(new.is_dir());
        assert_eq!(word(make_one(s.0.join("a/b").to_str().unwrap(), &wanted, &|| true)), Err(CheckCode::Missing));
        assert!(!s.0.join("a").exists());
    }

    /// Whatever else is wrong in the settings is no fault of the folder that is tried, and what is wrong with this
    /// folder stays wrong when it is the one that is saved already.
    #[test]
    fn a_folder_overlaps_when_the_settings_have_a_problem_only_with_it() {
        let settings = |staging: &str, movies: &str, tuning: &str| Settings {
            staging_root: Some(staging.to_string()),
            movies_root: Some(movies.to_string()),
            tuning_root: Some(tuning.to_string()),
            ..Settings::default()
        };
        let fine = settings("/pc/work", "/share/movies", "/pc/tuning");
        for (name, root, overlaps) in [
            ("staging_root", "/share/movies/work", true),
            ("movies_root", "/pc", true),
            ("tv_root", "/pc/work", true),
            ("tuning_root", "/pc/work/tuning", true),
            ("staging_root", "/pc/other", false),
            ("movies_root", "/share/films", false),
            ("tv_root", "/share/shows", false),
            ("tuning_root", "/share/tuning", false),
        ] {
            assert_eq!(overlap(&fine, name, root).is_some(), overlaps, "{name} {root}");
        }
        // The tuning folder is wrong already.
        let wrong = settings("/pc/work", "/share/movies", "/share/movies/tuning");
        assert!(!wrong.validate().is_empty());
        assert_eq!(overlap(&wrong, "staging_root", "/pc/other"), None);
        assert!(overlap(&wrong, "staging_root", "/share/movies/work").is_some());
        for again in ["/share/movies/tuning", "/Share/Movies/Tuning/", "/share/movies/other"] {
            assert!(overlap(&wrong, "tuning_root", again).is_some(), "{again}");
        }
        assert_eq!(overlap(&wrong, "tuning_root", "/pc/tuning"), None);
        assert!(overlap(&wrong, "movies_root", "/share/movies").is_some());
        assert_eq!(overlap(&wrong, "movies_root", "/share/films"), None);
    }

    #[test]
    fn a_panic_leaves_only_the_name_of_the_value() {
        let failed = caught("tmdb_token", || panic!("sentinel-5d1e"));
        assert_eq!(failed.unwrap_err(), "the check of tmdb_token failed inside lazymkv");
        let fine = caught("tmdb_token", || check("tmdb_token", CheckCode::Ok, String::new()));
        assert_eq!(fine.unwrap().code, CheckCode::Ok);
    }
}
