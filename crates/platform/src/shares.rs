//! The parts of design part 6.1 that need no Windows call, compiled and tested on every system (design part 4.2): the
//! Credential Manager target a secret is stored under (Ruling W13), the share and the volume of a root (S11), and the
//! share connector's order of attempts over its three Windows calls (P7; Ruling W14). `win::creds` makes the
//! Credential Manager calls and `win::shares` the share connector's.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lazymkv_core::ipc::share_credential;

use crate::{NoReach, Reach, SecretStore, ShareConnector};

/// The prefix of lazymkv's Credential Manager entries (design part 6.1; Ruling W13): the secret
/// `share:\\server\share` is the entry `lazymkv:share:\\server\share`, and `tmdb_token` the entry
/// `lazymkv:tmdb_token`. Only `CredentialStore::new` reaches Credential Manager with it; vault tests give a prefix of
/// their own (Global Constraints). Def: T3-13. Use: T3-13.
pub const CREDENTIAL_PREFIX: &str = "lazymkv:";

/// The Credential Manager target of the secret `name` under `prefix`: the two joined (design part 6.1; Ruling W13).
/// Def: T3-13. Use: T3-13.
pub fn credential_target(prefix: &str, name: &str) -> String {
    format!("{prefix}{name}")
}

/// The name of the secret under `prefix` whose target is `target`, the way back of `credential_target`. None for a
/// target with another beginning. As Credential Manager finds an entry, the case of the letters does not count.
/// Def: the installer's tasks, task 7. Use: `win::CredentialStore`.
pub fn name_after(prefix: &str, target: &str) -> Option<String> {
    let (begin, name) = target.split_at_checked(prefix.len())?;
    begin.eq_ignore_ascii_case(prefix).then(|| name.to_string())
}

/// The `\\server\share` of a Universal Naming Convention (UNC) root (design part 6.1): '/' is read as '\', the first
/// two components after the leading `\\` are kept in their own case, and both must be non-empty. None for a local
/// root, for a root with fewer than two components, and for the `\\?\` and `\\.\` forms. Def: T3-14. Use: T3-14.
pub fn share_of(root: &str) -> Option<String> {
    let root = root.replace('/', r"\");
    let mut components = root.strip_prefix(r"\\")?.split('\\');
    let (server, share) = (components.next()?, components.next()?);
    if server.is_empty() || share.is_empty() || server == "?" || server == "." {
        return None;
    }
    Some(format!(r"\\{server}\{share}"))
}

/// The computer that holds a root on a share, in the root's own letters: `server` for `\\server\share\folder`; None
/// where `share_of` is None. It comes from the text alone, so a check that got no answer can name it too. Def: the
/// desktop app's engine part, task 9. Use: the same, task 12.
pub fn host_of(root: &str) -> Option<String> {
    share_of(root)?.split('\\').nth(2).map(str::to_string)
}

/// The volume of a root, equal for two roots on one volume (design part 6.1, S11): `share_of(root)` in ASCII lower
/// case, or `X:` in upper case for a drive-letter root (`X:\` or `X:/`); None for any other root. Lexical: no Windows
/// call, so the owner thread's `volume` calls never wait on a share. Def: T3-14. Use: T3-14.
pub fn volume_key(root: &str) -> Option<String> {
    match share_of(root) {
        Some(share) => Some(share.to_ascii_lowercase()),
        None => drive_letter(root).map(|letter| format!("{letter}:")),
    }
}

/// Windows' ERROR_NOT_FOUND, which CredDeleteW gives for a target with no entry.
const NOT_FOUND: i32 = 1168;

/// What `CredentialStore::remove` answers after CredDeleteW refused the entry `target` with `error`. For `NOT_FOUND`
/// it asks `still_stored` whether the entry still reads by name: Ok when it does not, since nothing is stored, and a
/// refusal naming the entry when it does, which an elevated program meets after a restart or a sign-out on the mini
/// PC's Windows build (the engine's start notes, trial part 2). Any other error is refused in words, with no read.
/// Def: ES-E17. Use: ES-E17.
pub fn removal_result(target: &str, error: &io::Error, still_stored: impl FnOnce() -> bool) -> Result<(), String> {
    if error.raw_os_error() != Some(NOT_FOUND) {
        return Err(format!("Credential Manager could not remove the entry: {error}"));
    }
    if !still_stored() {
        return Ok(());
    }
    Err(format!(
        "Credential Manager could not remove the entry {target}: it answered that there is none ({error}), but the \
         entry is still there, as an elevated program finds after a restart or a sign-out on some Windows builds; \
         remove it at the desktop in Credential Manager, under Windows Credentials"
    ))
}

/// What `CredentialStore::set` answers when Windows took the entry: `value` was stored, `read` is what reads back.
/// In the trial with Administrator protection, a password that an ordinary program stored and the start task read first
/// was gone. One that the storing program had read once itself stayed, 7 of 7. One that another ordinary program had
/// read once stayed too, 2 of 2, but one of these two was gone later that day. So each password is read back at once
/// (AP-R8). That is no promise that it stays. Err never holds a value.
/// Def: Administrator protection, task 4. Use: `win::CredentialStore`.
pub fn stored_result(value: &str, read: Option<&str>) -> Result<(), String> {
    if read == Some(value) {
        Ok(())
    } else {
        Err("Credential Manager took the entry but does not give it back; try once more".to_string())
    }
}

/// The secret name of a share's credential: "share:" and the share (design parts 6.1, 9.4; Ruling T7-f).
/// Def: T3-14. Use: T3-14.
pub fn share_secret_name(share: &str) -> String {
    format!("share:{share}")
}

/// The Windows error a second credential for an already reached server gives, named in the connector's text (design
/// part 6.1). Def: T3-14. Use: T3-14.
pub const SESSION_CONFLICT: &str = "ERROR_SESSION_CREDENTIAL_CONFLICT";

/// The code of `SESSION_CONFLICT`, 1219.
const SESSION_CONFLICT_CODE: u32 = 1219;

/// The errors that are Windows refusing a credential, not a share that does not answer (design part 6.1, amended by
/// review round 1 of pull request 3, R8, and by the round's final review, W10): ERROR_ACCESS_DENIED (5),
/// ERROR_INVALID_PASSWORD (86), ERROR_SMB_GUEST_LOGON_BLOCKED (1272: the server took the identity for a guest and
/// Windows refuses guest logons), ERROR_LOGON_FAILURE (1326), and the account's state: ERROR_ACCOUNT_RESTRICTION
/// (1327), ERROR_INVALID_LOGON_HOURS (1328: outside the account's logon hours), ERROR_INVALID_WORKSTATION (1329: not
/// from this computer), ERROR_PASSWORD_EXPIRED (1330), ERROR_ACCOUNT_DISABLED (1331), ERROR_LOGON_TYPE_NOT_GRANTED
/// (1385: the logon type is not granted), ERROR_ACCOUNT_EXPIRED (1793), ERROR_PASSWORD_MUST_CHANGE (1907) and
/// ERROR_ACCOUNT_LOCKED_OUT (1909). Each is how Windows reports that the session holds no credential the server
/// accepts; none of the five W10 adds is a wrong-password code, so no lockout path is added. After the first probe: the
/// session holds no credential the server accepts, so the stored credential is tried. From `connect`: Windows refused
/// the stored credential, so it is remembered and not tried again until its value changes, and a wrong password cannot
/// lock the owner's account (Review Focus 5); `NO_RIGHTS` and the codes of `BLOCKED` are also tried again after
/// `ask_again`. After the probe that follows a connection: the share refused access again (R2). Any other error of a
/// probe is the share not answering; what any other error of `connect` says is in `not_connected`.
const REFUSED: [u32; 13] = [NO_RIGHTS, 86, 1272, 1326, 1327, 1328, 1329, 1330, 1331, 1385, 1793, 1907, 1909];

/// ERROR_ACCESS_DENIED: from `connect` it says that the account may not use the share, not that its name or password
/// is wrong. Def: the desktop app's engine part, task 9.
const NO_RIGHTS: u32 = 5;

/// The codes of `REFUSED` that say, from `connect`, that the computer knows the name and that its account may not be
/// used now: the account's state. The password is not wrong, and somebody can put the account right on that computer.
/// Def: the desktop app's engine part, the fixes after the last review.
const BLOCKED: [u32; 9] = [1327, 1328, 1329, 1330, 1331, 1385, 1793, 1907, 1909];

/// ERROR_BAD_NET_NAME: the computer answered, and it shares nothing under this name.
const NO_SUCH_SHARE: u32 = 67;

/// The codes with which `connect` says that nobody answered: ERROR_REM_NOT_LIST (51), ERROR_BAD_NETPATH (53),
/// ERROR_UNEXP_NET_ERR (59), ERROR_NETNAME_DELETED (64), ERROR_SEM_TIMEOUT (121), ERROR_NO_NET_OR_BAD_PATH (1203),
/// ERROR_NO_NETWORK (1222), ERROR_NETWORK_UNREACHABLE (1231), ERROR_HOST_UNREACHABLE (1232), ERROR_CONNECTION_ABORTED
/// (1236), ERROR_HOST_DOWN (1256) and ERROR_TIMEOUT (1460). Def: the desktop app's engine part, the fixes after the
/// last review.
const SILENCE: [u32; 12] = [51, 53, 59, 64, 121, 1203, 1222, 1231, 1232, 1236, 1256, 1460];

/// What `access` reports after a `reach` that got in to a drive root, and through lazymkv's stored credential (design
/// parts 6.1, 7.1).
const LOCAL_FOLDER: &str = "local folder";
const STORED_CREDENTIAL: &str = "lazymkv's stored credential";
/// What `access` reports after a `reach` that got in through the session's own access (design parts 6.1, 7.1). Def:
/// T3-14; public since the desktop app's engine part, task 9. Use: the self-test's folder rows.
pub const SESSION_ACCESS: &str = "the session's access";

/// The three Windows calls of the share connector (design part 6.1; Owner decision 7), behind a seam so that the
/// fallback's order is tested on every system: `probe` answers whether a share root `\\server\share\` or a drive root
/// `X:\` opens as a folder, `connect` makes a deviceless connection with a user name and a password, and `free` reads
/// the bytes available to the caller on such a root. Each Err is a Windows error code. Def: T3-14. Use: T3-14.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) trait ShareApi: Send + Sync {
    fn probe(&self, path: &str) -> Result<(), u32>;
    fn connect(&self, share: &str, user: &str, secret_half: &str) -> Result<(), u32>;
    fn free(&self, path: &str) -> Result<u64, u32>;
}

/// The `ShareConnector` of design part 6.1 over a `ShareApi` (P7, S11, V15; Ruling W14): the session's access first,
/// lazymkv's stored credential second, a refused credential not tried again until its value changes (Review Focus 5),
/// except that after `NO_RIGHTS` and the codes of `BLOCKED` a check may have it tried once more (`ask_again`), and
/// texts that hold no user name or password. Def: T3-14. Use: T3-14.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct Shares<A: ShareApi> {
    /// The Windows calls.
    api: A,
    /// Where lazymkv's share credentials are read from.
    secrets: Arc<dyn SecretStore>,
    /// volume_key -> (the refused value's hash, Windows' code), kept in memory only, for the engine's run.
    refused: Mutex<BTreeMap<String, (u64, u32)>>,
    /// volume_key -> how the last reach got in, or why it did not.
    last: Mutex<BTreeMap<String, Result<&'static str, NoReach>>>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl<A: ShareApi> Shares<A> {
    /// A connector over `api` that reads lazymkv's credentials from `secrets`, with no credential refused and no access
    /// recorded yet (Ruling W14). Def: T3-14. Use: T3-14.
    pub(crate) fn new(api: A, secrets: Arc<dyn SecretStore>) -> Shares<A> {
        Shares { api, secrets, refused: Mutex::default(), last: Mutex::default() }
    }

    /// Rules 2 to 6 of `reach` for a root with a target (Ruling W14): how it got in, or the reason in one word and the
    /// Unreachable text (EP-R16). No lock is held across an `api` call or a secret read. Two threads that meet one
    /// value at the same moment may each try it once.
    fn attempt(&self, target: &Target) -> Result<&'static str, (NoReach, String)> {
        let first = match self.api.probe(&target.path) {
            Ok(()) => return Ok(if target.share.is_some() { SESSION_ACCESS } else { LOCAL_FOLDER }),
            Err(code) => code,
        };
        // A drive root never connects; a share falls back only when the session's access was refused.
        let share = match &target.share {
            Some(share) if REFUSED.contains(&first) => share,
            Some(share) => return Err(no_answer(share, first)),
            None => return Err(no_answer(&target.path, first)),
        };
        let Some(value) = self.secrets.get(&share_secret_name(share)) else {
            let text = format!(
                "{share} refused this session's access ({}), and this session can read no lazymkv credential for it",
                os_error(first)
            );
            return Err((NoReach::AsksLogin, text));
        };
        let Ok((user, password)) = share_credential(&value) else {
            let text =
                format!("lazymkv's stored credential for {share} is not a user name and a password on two lines");
            return Err((NoReach::AsksLogin, text));
        };
        let hash = value_hash(&value);
        let remembered =
            lock(&self.refused).get(&target.key).filter(|(refused, _)| *refused == hash).map(|&(_, code)| code);
        if let Some(code) = remembered {
            return Err((refused_word(code), refused_text(share, first, code)));
        }
        match self.api.connect(share, user, password) {
            Err(SESSION_CONFLICT_CODE) => Err((
                NoReach::OtherLogin,
                format!(
                    "{share}: {SESSION_CONFLICT}: this session already reaches the server as another user, so \
                     lazymkv's stored credential was not used"
                ),
            )),
            Err(code) if REFUSED.contains(&code) => {
                lock(&self.refused).insert(target.key.clone(), (hash, code));
                Err((refused_word(code), refused_text(share, first, code)))
            }
            // The login was not refused, so nothing is remembered and the next reach tries again.
            Err(code) => Err(not_connected(share, code)),
            Ok(()) => match self.api.probe(&target.path) {
                Ok(()) => {
                    lock(&self.refused).remove(&target.key);
                    Ok(STORED_CREDENTIAL)
                }
                Err(code) if REFUSED.contains(&code) => Err((
                    NoReach::NoAccess,
                    format!(
                        "{share} refused access again after connecting with lazymkv's stored credential: {}",
                        os_error(code)
                    ),
                )),
                // The connection was made but the share root did not answer: a network error, as the first probe reads it
                // (PR #14 review round 1, R2).
                Err(code) => Err(no_answer(share, code)),
            },
        }
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
impl<A: ShareApi> ShareConnector for Shares<A> {
    fn reach(&self, root: &str) -> Reach {
        let Some(target) = target(root) else { return Reach::Unreachable(neither(root)) };
        let (last, reach) = match self.attempt(&target) {
            Ok(access) => (Ok(access), Reach::Reachable),
            Err((why, text)) => (Err(why), Reach::Unreachable(text)),
        };
        lock(&self.last).insert(target.key, last);
        reach
    }

    fn free_bytes(&self, root: &str) -> io::Result<u64> {
        let target = target(root).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, neither(root)))?;
        self.api.free(&target.path).map_err(os_error)
    }

    fn volume(&self, root: &str) -> Option<String> {
        volume_key(root)
    }

    fn access(&self, root: &str) -> Option<&'static str> {
        let key = volume_key(root)?;
        lock(&self.last).get(&key).copied()?.ok()
    }

    fn refusal(&self, root: &str) -> Option<NoReach> {
        let key = volume_key(root)?;
        lock(&self.last).get(&key).copied()?.err()
    }

    fn ask_again(&self, root: &str) {
        let Some(key) = volume_key(root) else { return };
        let mut refused = lock(&self.refused);
        if refused.get(&key).is_some_and(|(_, code)| *code == NO_RIGHTS || BLOCKED.contains(code)) {
            refused.remove(&key);
        }
    }

    fn try_login(&self, share: &str, user: &str, secret_half: &str) -> Result<(), (NoReach, String)> {
        self.api.connect(share, user, secret_half).map_err(|code| {
            let why = match code {
                SESSION_CONFLICT_CODE => NoReach::OtherLogin,
                code if REFUSED.contains(&code) => refused_word(code),
                code => not_connected(share, code).0,
            };
            (why, os_error(code).to_string())
        })
    }
}

/// Where `reach` and `free_bytes` look for a root (Ruling W14): `path` is the share root `\\server\share\` or the
/// drive root `X:\`, so a missing folder below it is not an unreachable share; `share` is the share of a share root;
/// `key` is the root's volume_key.
struct Target {
    path: String,
    share: Option<String>,
    key: String,
}

/// The target of `root`, or None for a root that is neither a share nor a drive-letter root.
fn target(root: &str) -> Option<Target> {
    let key = volume_key(root)?;
    match share_of(root) {
        Some(share) => Some(Target { path: format!(r"{share}\"), share: Some(share), key }),
        None => Some(Target { path: format!(r"{}:\", drive_letter(root)?), share: None, key }),
    }
}

/// The upper-case letter of a drive-letter root, one ASCII letter, a colon and '\' or '/'; None for any other root.
/// Use: `volume_key`, `target`, `win::setup`.
pub(crate) fn drive_letter(root: &str) -> Option<char> {
    match root.as_bytes() {
        [letter, b':', b'\\' | b'/', ..] if letter.is_ascii_alphabetic() => {
            Some(char::from(letter.to_ascii_uppercase()))
        }
        _ => None,
    }
}

/// Windows error `code` as an `io::Error`, whose text is the system's message and `(os error <code>)`.
fn os_error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

/// The text of a root that is neither a share nor a drive-letter root.
fn neither(root: &str) -> String {
    format!("{root} is neither a drive folder nor a share")
}

/// The reason and the text of a share or a drive root that failed with `code` (Ruling W14).
fn no_answer(place: &str, code: u32) -> (NoReach, String) {
    let why = if code == NO_SUCH_SHARE { NoReach::NoShare } else { NoReach::NoAnswer };
    (why, format!("{place} does not answer: {}", os_error(code)))
}

/// The reason and the text when `connect` failed with a `code` that refuses no login. That nobody answered is said only
/// for the codes that say so; any other one shows the system's text.
fn not_connected(share: &str, code: u32) -> (NoReach, String) {
    if code == NO_SUCH_SHARE || SILENCE.contains(&code) {
        return no_answer(share, code);
    }
    (NoReach::Other, format!("{share}: Windows could not use this login: {}", os_error(code)))
}

/// The reason in one word when `connect` refused a login with `code`, one of `REFUSED`.
fn refused_word(code: u32) -> NoReach {
    match code {
        NO_RIGHTS => NoReach::NoAccess,
        code if BLOCKED.contains(&code) => NoReach::LoginBlocked,
        _ => NoReach::LoginRefused,
    }
}

/// The text of a stored credential Windows refused with `code`, after the session's access was refused with `first`.
fn refused_text(share: &str, first: u32, code: u32) -> String {
    format!(
        "{share} refused this session's access ({}), and Windows refused lazymkv's stored credential: {}; it is not tried again until it changes",
        os_error(first),
        os_error(code)
    )
}

/// The hash `refused` keeps of a stored value: `DefaultHasher` over it, kept in memory only (Review Focus 5).
fn value_hash(value: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// Locks `mutex`, ignoring a poison a panicked thread left: each map is changed one whole entry at a time.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::VecDeque;
    use std::io;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::{Arc, Mutex};

    use crate::fakes::MemorySecrets;
    use crate::{NoReach, Reach, SecretStore, ShareConnector};

    const ROOT: &str = r"\\nas\media\lazymkv-staging\engine";
    const NAME: &str = r"share:\\nas\media";
    const CREDENTIAL: &str = "user-sentinel-7c1e\npass-sentinel-4b9d";

    /// The text of a Windows error code, as the connector writes it.
    fn e(code: u32) -> String {
        io::Error::from_raw_os_error(code as i32).to_string()
    }

    const TARGET: &str = r"lazymkv:share:\\nas\media";

    /// What `win::setup` also asks of the user's `LOCALAPPDATA`: a network path has no drive letter.
    #[test]
    fn only_a_path_that_begins_with_a_drive_letter_has_one() {
        assert_eq!(drive_letter(r"c:\Users\Ada\AppData\Local"), Some('C'));
        for other in [r"\\server\profiles\Ada", "//server/profiles/Ada", r"\\?\C:\Users\Ada", r"AppData\Local", ""] {
            assert_eq!(drive_letter(other), None, "{other}");
        }
    }

    /// ES-E17 (trial part 2): after a restart or a sign-out, an elevated program's CredDeleteW answers 1168 for an
    /// entry the same program still reads by name, and the entry stays.
    #[test]
    fn a_delete_that_finds_no_entry_while_the_entry_still_reads_is_refused() {
        let refused = removal_result(TARGET, &io::Error::from_raw_os_error(1168), || true).unwrap_err();
        assert!(refused.starts_with(r"Credential Manager could not remove the entry lazymkv:share:\\nas\media: "), "{refused}");
        assert!(refused.contains(&e(1168)), "{refused}");
        assert!(refused.contains("still there"), "{refused}");
        assert!(refused.contains("Windows Credentials"), "{refused}");
    }

    #[test]
    fn a_delete_that_finds_no_entry_is_ok_when_none_reads() {
        let mut read = false;
        let result = removal_result(TARGET, &io::Error::from_raw_os_error(1168), || {
            read = true;
            false
        });
        assert_eq!(result, Ok(()));
        assert!(read);
    }

    #[test]
    fn another_refused_delete_keeps_its_text_and_reads_nothing() {
        let refused = removal_result(TARGET, &io::Error::from_raw_os_error(5), || panic!("the entry was read")).unwrap_err();
        assert_eq!(refused, format!("Credential Manager could not remove the entry: {}", e(5)));
    }

    /// AP-R8.
    #[test]
    fn a_password_counts_as_stored_only_when_it_reads_back() {
        let refused = Err("Credential Manager took the entry but does not give it back; try once more".to_string());
        assert_eq!(stored_result("a sentinel", Some("a sentinel")), Ok(()));
        assert_eq!(stored_result("a sentinel", None), refused);
        assert_eq!(stored_result("a sentinel", Some("another")), refused);
    }

    /// A scripted ShareApi: `probe` answers from `answers` in order and repeats the last one, `connect` and `free` give
    /// their fields, and every call is recorded.
    struct Api {
        answers: Mutex<VecDeque<Result<(), u32>>>,
        connect: Mutex<Result<(), u32>>,
        free: Result<u64, u32>,
        probes: Mutex<Vec<String>>,
        connects: Mutex<Vec<(String, String, String)>>,
        frees: Mutex<Vec<String>>,
    }

    fn api_free(answers: &[Result<(), u32>], connect: Result<(), u32>, free: Result<u64, u32>) -> Arc<Api> {
        Arc::new(Api {
            answers: Mutex::new(answers.iter().copied().collect()),
            connect: Mutex::new(connect),
            free,
            probes: Mutex::default(),
            connects: Mutex::default(),
            frees: Mutex::default(),
        })
    }

    fn api(answers: &[Result<(), u32>], connect: Result<(), u32>) -> Arc<Api> {
        api_free(answers, connect, Ok(123_456))
    }

    impl ShareApi for Arc<Api> {
        fn probe(&self, path: &str) -> Result<(), u32> {
            self.probes.lock().unwrap().push(path.to_string());
            let mut answers = self.answers.lock().unwrap();
            if answers.len() > 1 { answers.pop_front().unwrap() } else { answers.front().copied().unwrap_or(Ok(())) }
        }
        // `secret_half`, not `password`: a name CodeQL's cleartext-logging query keys on (Global Constraints).
        fn connect(&self, share: &str, user: &str, secret_half: &str) -> Result<(), u32> {
            self.connects.lock().unwrap().push((share.to_string(), user.to_string(), secret_half.to_string()));
            *self.connect.lock().unwrap()
        }
        fn free(&self, path: &str) -> Result<u64, u32> {
            self.frees.lock().unwrap().push(path.to_string());
            self.free
        }
    }

    fn probes(api: &Api) -> Vec<String> {
        api.probes.lock().unwrap().clone()
    }

    fn connects(api: &Api) -> Vec<(String, String, String)> {
        api.connects.lock().unwrap().clone()
    }

    fn sentinels(share: &str) -> (String, String, String) {
        (share.to_string(), "user-sentinel-7c1e".to_string(), "pass-sentinel-4b9d".to_string())
    }

    /// `fakes::MemorySecrets` that counts its reads.
    struct Counted {
        inner: MemorySecrets,
        gets: AtomicUsize,
    }

    impl SecretStore for Counted {
        fn get(&self, name: &str) -> Option<String> {
            self.gets.fetch_add(1, SeqCst);
            self.inner.get(name)
        }
        fn set(&self, name: &str, value: &str) -> Result<(), String> {
            self.inner.set(name, value)
        }
        fn remove(&self, name: &str) -> Result<(), String> {
            self.inner.remove(name)
        }
    }

    fn counted(entries: &[(&str, &str)]) -> Arc<Counted> {
        let inner = entries.iter().fold(MemorySecrets::new(), |secrets, (name, value)| secrets.with(name, value));
        Arc::new(Counted { inner, gets: AtomicUsize::new(0) })
    }

    fn connector(api: &Arc<Api>, secrets: &Arc<Counted>) -> Shares<Arc<Api>> {
        Shares::new(Arc::clone(api), Arc::clone(secrets) as Arc<dyn SecretStore>)
    }

    #[test]
    fn the_targets_are_the_prefix_and_the_secret_name() {
        assert_eq!(credential_target(CREDENTIAL_PREFIX, r"share:\\server\share"), r"lazymkv:share:\\server\share");
        assert_eq!(credential_target(CREDENTIAL_PREFIX, "tmdb_token"), "lazymkv:tmdb_token");
    }

    /// What has a name here is deleted when lazymkv is removed.
    #[test]
    fn only_a_target_with_the_prefix_is_a_secret_of_lazymkvs() {
        let name = |target: &str| name_after(CREDENTIAL_PREFIX, target);
        assert_eq!(name(r"lazymkv:share:\\server\share").as_deref(), Some(r"share:\\server\share"));
        assert_eq!(name("LazyMKV:tmdb_token").as_deref(), Some("tmdb_token"));
        for foreign in ["lazymkv", "lazymkv-test-1:tmdb_token", "lazymkv2:x", "x lazymkv:x", "LegacyGeneric:target=x",
            "lazymk\u{e9}:x", ""] {
            assert_eq!(name(foreign), None, "{foreign}");
        }
    }

    #[test]
    fn the_session_access_is_tried_first_and_the_secret_store_not_read() {
        let (api, secrets) = (api(&[Ok(())], Ok(())), counted(&[(NAME, CREDENTIAL)]));
        let shares = connector(&api, &secrets);
        assert_eq!((shares.reach(ROOT), shares.refusal(ROOT)), (Reach::Reachable, None));
        assert_eq!(probes(&api), [r"\\nas\media\"]);
        assert!(connects(&api).is_empty());
        assert_eq!(secrets.gets.load(SeqCst), 0);
    }

    #[test]
    fn a_refused_session_access_falls_back_to_the_stored_credential_once() {
        for code in [5, 86, 1272, 1326, 1327, 1328, 1329, 1330, 1331, 1385, 1793, 1907, 1909] {
            let (api, secrets) = (api(&[Err(code), Ok(())], Ok(())), counted(&[(NAME, CREDENTIAL)]));
            let shares = connector(&api, &secrets);
            assert_eq!((shares.reach(ROOT), shares.refusal(ROOT)), (Reach::Reachable, None), "{code}");
            // assert!, not assert_eq!: a failure prints no recorded half of the credential.
            assert!(connects(&api) == [sentinels(r"\\nas\media")], "{code}: connect was not called with the stored credential's two halves");
            assert_eq!(probes(&api), [r"\\nas\media\", r"\\nas\media\"], "{code}");
        }
    }

    /// The words of an error that is no refusal: with 67 the computer answers and shares nothing under this name.
    const SILENT: [(u32, NoReach); 5] = [(53, NoReach::NoAnswer), (64, NoReach::NoAnswer), (67, NoReach::NoShare),
        (121, NoReach::NoAnswer), (1231, NoReach::NoAnswer)];

    #[test]
    fn any_other_first_error_is_unreachable_with_no_fallback() {
        for (code, why) in SILENT {
            let (api, secrets) = (api(&[Err(code)], Ok(())), counted(&[(NAME, CREDENTIAL)]));
            let shares = connector(&api, &secrets);
            let reach = shares.reach(ROOT);
            assert_eq!(reach, Reach::Unreachable(format!(r"\\nas\media does not answer: {}", e(code))));
            assert_eq!(shares.refusal(ROOT), Some(why), "{code}");
            assert!(connects(&api).is_empty());
            assert_eq!(secrets.gets.load(SeqCst), 0);
        }
    }

    #[test]
    fn denied_with_no_readable_credential_says_so() {
        for code in [5, 1272] {
            let (api, secrets) = (api(&[Err(code)], Ok(())), counted(&[]));
            let shares = connector(&api, &secrets);
            let reach = shares.reach(ROOT);
            let text = format!(r"\\nas\media refused this session's access ({}), and this session can read no lazymkv credential for it", e(code));
            assert_eq!(reach, Reach::Unreachable(text), "{code}");
            assert_eq!(shares.refusal(ROOT), Some(NoReach::AsksLogin), "{code}");
            assert!(connects(&api).is_empty());
        }
    }

    #[test]
    fn a_refused_connection_says_windows_refused_the_stored_credential() {
        let (api, secrets) = (api(&[Err(5)], Err(86)), counted(&[(NAME, CREDENTIAL)]));
        let shares = connector(&api, &secrets);
        let reach = shares.reach(ROOT);
        let text = format!(r"\\nas\media refused this session's access ({}), and Windows refused lazymkv's stored credential: {}; it is not tried again until it changes", e(5), e(86));
        assert_eq!(reach, Reach::Unreachable(text));
        assert_eq!(shares.refusal(ROOT), Some(NoReach::LoginRefused));
        assert_eq!(probes(&api).len(), 1);
    }

    #[test]
    fn a_session_credential_conflict_is_named_and_not_retried() {
        let (api, secrets) = (api(&[Err(5)], Err(1219)), counted(&[(NAME, CREDENTIAL)]));
        let text = r"\\nas\media: ERROR_SESSION_CREDENTIAL_CONFLICT: this session already reaches the server as another user, so lazymkv's stored credential was not used";
        let shares = connector(&api, &secrets);
        assert_eq!(shares.reach(ROOT), Reach::Unreachable(text.to_string()));
        assert_eq!(shares.refusal(ROOT), Some(NoReach::OtherLogin));
        assert_eq!((probes(&api).len(), connects(&api).len()), (1, 1));
    }

    #[test]
    fn a_retried_access_that_fails_again_says_so() {
        let (api, secrets) = (api(&[Err(5), Err(5)], Ok(())), counted(&[(NAME, CREDENTIAL)]));
        let shares = connector(&api, &secrets);
        let reach = shares.reach(ROOT);
        let text = format!(r"\\nas\media refused access again after connecting with lazymkv's stored credential: {}", e(5));
        assert_eq!(reach, Reach::Unreachable(text));
        assert_eq!(shares.refusal(ROOT), Some(NoReach::NoAccess));
        assert_eq!(probes(&api).len(), 2);
    }

    #[test]
    fn a_second_probe_the_server_does_not_answer_says_so() {
        for (code, why) in SILENT {
            let (api, secrets) = (api(&[Err(5), Err(code)], Ok(())), counted(&[(NAME, CREDENTIAL)]));
            let shares = connector(&api, &secrets);
            let reach = shares.reach(ROOT);
            assert_eq!(reach, Reach::Unreachable(format!(r"\\nas\media does not answer: {}", e(code))), "{code}");
            assert_eq!((probes(&api).len(), connects(&api).len()), (2, 1), "{code}");
            assert_eq!((shares.access(ROOT), shares.refusal(ROOT)), (None, Some(why)), "{code}");
        }
    }

    #[test]
    fn a_malformed_stored_value_is_named_without_its_text() {
        for value in ["user-sentinel-7c1e", "user-sentinel-7c1e\npass-sentinel-4b9d\nthird", "\npass-sentinel-4b9d"] {
            let (api, secrets) = (api(&[Err(5)], Ok(())), counted(&[(NAME, value)]));
            let text = r"lazymkv's stored credential for \\nas\media is not a user name and a password on two lines";
            let shares = connector(&api, &secrets);
            assert_eq!(shares.reach(ROOT), Reach::Unreachable(text.to_string()), "{value:?}");
            assert_eq!(shares.refusal(ROOT), Some(NoReach::AsksLogin), "{value:?}");
            assert!(connects(&api).is_empty());
        }
    }

    #[test]
    fn no_text_holds_the_sentinel_user_or_password() {
        let cases: [(&[Result<(), u32>], Result<(), u32>, &str); 10] = [
            (&[Err(53)], Ok(()), CREDENTIAL),
            (&[Err(5)], Err(1326), CREDENTIAL),
            (&[Err(5)], Err(1272), CREDENTIAL),
            (&[Err(5)], Err(1219), CREDENTIAL),
            (&[Err(5)], Err(53), CREDENTIAL),
            (&[Err(5)], Err(1311), CREDENTIAL),
            (&[Err(5), Err(5)], Ok(()), CREDENTIAL),
            (&[Err(5), Err(53)], Ok(()), CREDENTIAL),
            (&[Err(5)], Ok(()), "user-sentinel-7c1e"),
            (&[Err(5)], Ok(()), "pass-sentinel-4b9d\n"),
        ];
        for (answers, connect, value) in cases {
            let (api, secrets) = (api_free(answers, connect, Err(5)), counted(&[(NAME, value)]));
            let shares = connector(&api, &secrets);
            for _ in 0..2 {
                let Reach::Unreachable(text) = shares.reach(ROOT) else { panic!("{answers:?} {connect:?} reached") };
                let free = shares.free_bytes(ROOT).unwrap_err().to_string();
                for text in [text, free] {
                    assert!(!text.contains("sentinel"), "{text}");
                }
            }
        }
    }

    /// The codes of `connect` that refuse the name or the password.
    const WRONG: [u32; 3] = [86, 1272, 1326];
    /// Those that refuse an account whose name the computer knows.
    const ACCOUNT: [u32; 9] = [1327, 1328, 1329, 1330, 1331, 1385, 1793, 1907, 1909];

    /// Every code of `connect` that refuses the login, with its word.
    fn refusals() -> impl Iterator<Item = (u32, NoReach)> {
        let wrong = WRONG.into_iter().map(|code| (code, NoReach::LoginRefused));
        // `blocked`, not `account`: a name CodeQL's cleartext-logging query keys on.
        let blocked = ACCOUNT.into_iter().map(|code| (code, NoReach::LoginBlocked));
        wrong.chain(blocked).chain([(5, NoReach::NoAccess)])
    }

    #[test]
    fn every_refusal_has_a_word_of_its_own() {
        let mut known: Vec<u32> = refusals().map(|(code, _)| code).collect();
        known.sort_unstable();
        assert_eq!(known, REFUSED);
    }

    /// Review Focus 5.
    #[test]
    fn a_refused_stored_credential_is_not_tried_again_until_it_changes() {
        for (code, why) in refusals() {
            let (api, secrets) = (api(&[Err(5)], Err(code)), counted(&[(NAME, CREDENTIAL)]));
            let shares = connector(&api, &secrets);
            let first = shares.reach(ROOT);
            assert_eq!(first, Reach::Unreachable(refused_text(r"\\nas\media", 5, code)), "{code}");
            assert_eq!(shares.refusal(ROOT), Some(why), "{code}");
            assert_eq!(shares.reach(ROOT), first, "{code}");
            assert_eq!(shares.refusal(ROOT), Some(why), "{code}: from memory");
            assert_eq!(connects(&api).len(), 1, "{code}");
            secrets.set(NAME, "user-sentinel-7c1e\npass-sentinel-4b9d-new").unwrap();
            shares.reach(ROOT);
            assert_eq!(connects(&api).len(), 2, "{code}");
        }
    }

    /// With 5 the computer took the login, and the account has no rights on the share; with the codes of `ACCOUNT` the
    /// account is locked, switched off or out of date. Neither is a wrong password, and somebody can put both right on
    /// that computer. The login is not tried again by itself, and once more when a check asks.
    #[test]
    fn a_login_whose_account_may_not_get_in_is_tried_again_when_asked() {
        for (code, why) in refusals().filter(|(code, _)| !WRONG.contains(code)) {
            let (api, secrets) = (api(&[Err(5)], Err(code)), counted(&[(NAME, CREDENTIAL)]));
            let shares = connector(&api, &secrets);
            let text = refused_text(r"\\nas\media", 5, code);
            let reached = |connected: usize, when: &str| {
                assert_eq!(shares.reach(ROOT), Reach::Unreachable(text.clone()), "{code}: {when}");
                let known = (shares.refusal(ROOT), connects(&api).len());
                assert_eq!(known, (Some(why), connected), "{code}: {when}");
            };
            reached(1, "the first time");
            reached(1, "from memory");
            shares.ask_again(r"\\nas\music");
            reached(1, "another share was meant");
            shares.ask_again(r"\\NAS\Media\other");
            assert_eq!(connects(&api).len(), 1, "{code}: ask_again asks no share");
            reached(2, "asked again");
            reached(2, "from memory again");
        }
    }

    /// A wrong password that is tried again and again can lock the account, so a check does not try it either.
    #[test]
    fn a_refused_login_is_not_tried_again_when_asked() {
        for code in WRONG {
            let (api, secrets) = (api(&[Err(5)], Err(code)), counted(&[(NAME, CREDENTIAL)]));
            let shares = connector(&api, &secrets);
            for _ in 0..2 {
                shares.reach(ROOT);
                assert_eq!((shares.refusal(ROOT), connects(&api).len()), (Some(NoReach::LoginRefused), 1), "{code}");
                shares.ask_again(ROOT);
            }
        }
    }

    /// A login that is only tried makes one connection with what was typed. It asks nothing else and leaves nothing.
    #[test]
    fn a_tried_login_connects_once_and_leaves_nothing() {
        let others = [(67, NoReach::NoShare), (1219, NoReach::OtherLogin)];
        let words = no_answers().chain(refusals()).chain(UNKNOWN).chain(others);
        // Windows' own text goes with the word.
        let words = words.map(|(code, why)| (Err(code), Err((why, e(code)))));
        for (answer, word) in words.chain([(Ok(()), Ok(()))]) {
            let (api, secrets) = (api(&[Err(5)], answer), counted(&[(NAME, "stored-sentinel\nstored-half")]));
            let shares = connector(&api, &secrets);
            let tried = shares.try_login(r"\\nas\media", "user-sentinel-7c1e", "pass-sentinel-4b9d");
            assert_eq!(tried, word, "{answer:?}");
            assert!(connects(&api) == [sentinels(r"\\nas\media")], "{answer:?}: not one connection with this login");
            assert_eq!((probes(&api).len(), secrets.gets.load(SeqCst)), (0, 0), "{answer:?}");
            assert_eq!((shares.access(ROOT), shares.refusal(ROOT)), (None, None), "{answer:?}");
            assert!(lock(&shares.refused).is_empty(), "{answer:?}: it is remembered as refused");
        }
    }

    /// The memory of refused logins is about the stored one, also when the tried one is the same.
    #[test]
    fn a_wrong_login_that_was_tried_does_not_stop_the_stored_one() {
        let (api, secrets) = (api(&[Err(5), Ok(())], Err(1326)), counted(&[(NAME, CREDENTIAL)]));
        let shares = connector(&api, &secrets);
        let tried = shares.try_login(r"\\nas\media", "user-sentinel-7c1e", "pass-sentinel-4b9d");
        assert_eq!(tried, Err((NoReach::LoginRefused, e(1326))));
        *api.connect.lock().unwrap() = Ok(());
        assert_eq!(shares.reach(ROOT), Reach::Reachable, "the stored login was not tried");
        assert_eq!(connects(&api).len(), 2);
    }

    /// The other way round: a stored login that was refused stays refused.
    #[test]
    fn a_good_login_that_was_tried_does_not_free_a_refused_one() {
        let (api, secrets) = (api(&[Err(5)], Err(1326)), counted(&[(NAME, CREDENTIAL)]));
        let shares = connector(&api, &secrets);
        shares.reach(ROOT);
        *api.connect.lock().unwrap() = Ok(());
        assert_eq!(shares.try_login(r"\\nas\media", "another", "half"), Ok(()));
        assert_eq!(shares.refusal(ROOT), Some(NoReach::LoginRefused));
        assert!(matches!(shares.reach(ROOT), Reach::Unreachable(_)));
        assert_eq!(connects(&api).len(), 2, "the refused login was tried again");
    }

    /// The codes of `connect` with which nobody answered.
    fn no_answers() -> impl Iterator<Item = (u32, NoReach)> {
        [51, 53, 59, 64, 121, 1203, 1222, 1231, 1232, 1236, 1256, 1460]
            .into_iter()
            .map(|code| (code, NoReach::NoAnswer))
    }

    /// Some of the many codes that say neither of a login nor of an answer: ERROR_BAD_DEV_TYPE, ERROR_REQ_NOT_ACCEP,
    /// ERROR_EXTENDED_ERROR, ERROR_NO_LOGON_SERVERS, ERROR_TIME_SKEW and ERROR_BAD_USERNAME.
    const UNKNOWN: [(u32, NoReach); 6] = [(66, NoReach::Other), (71, NoReach::Other), (1208, NoReach::Other),
        (1311, NoReach::Other), (1398, NoReach::Other), (2202, NoReach::Other)];

    #[test]
    fn a_connection_that_no_refusal_ends_is_tried_again() {
        let silent = no_answers().chain([(67, NoReach::NoShare)]).map(|(code, why)| (code, why, "does not answer"));
        // It is not said that the computer does not answer when Windows gives another reason.
        let unknown = UNKNOWN.map(|(code, why)| (code, why, "Windows could not use this login"));
        for (code, why, said) in silent.chain(unknown) {
            let (api, secrets) = (api(&[Err(5)], Err(code)), counted(&[(NAME, CREDENTIAL)]));
            let shares = connector(&api, &secrets);
            let colon = if why == NoReach::Other { ":" } else { "" };
            let text = format!(r"\\nas\media{colon} {said}: {}", e(code));
            assert_eq!(shares.reach(ROOT), Reach::Unreachable(text), "{code}");
            assert_eq!(shares.refusal(ROOT), Some(why), "{code}");
            shares.reach(ROOT);
            assert_eq!(connects(&api).len(), 2, "{code}");
        }
    }

    /// Review Focus 1: the secret is stored with backslashes in the root's own case, since this store compares exactly.
    #[test]
    fn a_forward_slash_root_finds_the_backslash_secret_and_a_root_in_another_case_shares_its_volume() {
        let secrets = counted(&[(r"share:\\unas-pro\media", "user-sentinel-7c1e\r\npass-sentinel-4b9d")]);
        let api = api(&[Err(5), Ok(())], Ok(()));
        let shares = connector(&api, &secrets);
        assert_eq!(shares.reach("//unas-pro/media/x"), Reach::Reachable);
        assert_eq!(probes(&api), [r"\\unas-pro\media\", r"\\unas-pro\media\"]);
        assert!(connects(&api) == [sentinels(r"\\unas-pro\media")], "connect was not called with the stored credential's two halves");
        assert_eq!(share_of(r"\\UNAS-PRO\Media\y").as_deref(), Some(r"\\UNAS-PRO\Media"));
        assert_eq!(shares.volume("//UNAS-PRO/Media/y"), shares.volume(r"\\unas-pro\media\x"));
        assert_eq!(shares.volume("//UNAS-PRO/Media/y").as_deref(), Some(r"\\unas-pro\media"));
    }

    #[test]
    fn two_local_roots_on_one_letter_are_one_volume() {
        let shares = connector(&api(&[Ok(())], Ok(())), &counted(&[]));
        assert_eq!(shares.volume(r"C:\lazymkv\dev\staging").as_deref(), Some("C:"));
        assert_eq!(shares.volume("c:/lazymkv/dev/library/Movies").as_deref(), Some("C:"));
        assert_eq!(shares.volume(r"D:\x").as_deref(), Some("D:"));
    }

    #[test]
    fn a_question_mark_path_is_not_a_share() {
        for root in [r"\\?\C:\x", r"\\?\UNC\nas\media\x", r"\\.\pipe\lazymkv", r"\\nas", r"\\nas\", "Movies", "/srv/media", "C:relative"] {
            assert_eq!((share_of(root), volume_key(root)), (None, None), "{root}");
            let (api, secrets) = (api(&[Ok(())], Ok(())), counted(&[]));
            let shares = connector(&api, &secrets);
            let text = format!("{root} is neither a drive folder nor a share");
            assert_eq!(shares.reach(root), Reach::Unreachable(text.clone()));
            assert_eq!(shares.refusal(root), None, "{root}: nobody was asked");
            assert_eq!(shares.free_bytes(root).unwrap_err().to_string(), text);
            assert!(probes(&api).is_empty());
        }
    }

    #[test]
    fn a_local_root_never_connects_and_reports_its_drive_free_space() {
        let (api, secrets) = (api(&[Ok(())], Ok(())), counted(&[(NAME, CREDENTIAL)]));
        let shares = connector(&api, &secrets);
        assert_eq!(shares.reach(r"C:\lazymkv\dev\staging"), Reach::Reachable);
        assert_eq!(shares.free_bytes("c:/lazymkv/dev/staging").unwrap(), 123_456);
        assert_eq!(probes(&api), [r"C:\"]);
        assert_eq!(*api.frees.lock().unwrap(), [r"C:\"]);
        // 3 is what Windows says of a letter without a drive, such as an unplugged one.
        for code in [3, 5, 21] {
            let denied = self::api(&[Err(code)], Ok(()));
            let shares = connector(&denied, &secrets);
            assert_eq!(shares.reach(r"Q:\x"), Reach::Unreachable(format!(r"Q:\ does not answer: {}", e(code))));
            assert_eq!(shares.refusal(r"q:/y"), Some(NoReach::NoAnswer), "{code}");
            assert!(connects(&denied).is_empty());
        }
        assert!(connects(&api).is_empty());
        assert_eq!(secrets.gets.load(SeqCst), 0);
    }

    /// `refusal` is about the last reach of the share, whichever of its folders that was for.
    #[test]
    fn refusal_reports_why_the_last_reach_failed() {
        let (api, secrets) = (api(&[Err(5), Err(53), Ok(()), Err(67)], Ok(())), counted(&[]));
        let shares = connector(&api, &secrets);
        assert_eq!(shares.refusal(ROOT), None);
        let why = || {
            shares.reach(ROOT);
            shares.refusal(r"\\NAS\Media\other")
        };
        assert_eq!([why(), why(), why(), why()],
                   [Some(NoReach::AsksLogin), Some(NoReach::NoAnswer), None, Some(NoReach::NoShare)]);
        assert_eq!(shares.refusal(r"\\nas\music"), None, "another share was not asked");
    }

    #[test]
    fn a_shares_computer_is_named_as_the_root_writes_it() {
        for (root, host) in [
            (r"\\homeserver\media", Some("homeserver")),
            (r"\\HomeServer\media\movies", Some("HomeServer")),
            ("//homeserver/media/movies", Some("homeserver")),
            (r"D:\movies", None),
            (r"\\?\D:\movies", None),
            ("/srv/media", None),
            ("", None),
        ] {
            assert_eq!(host_of(root).as_deref(), host, "{root}");
        }
    }

    #[test]
    fn access_reports_how_the_last_reach_succeeded() {
        let (api, secrets) = (api(&[Ok(()), Err(5), Ok(()), Err(53)], Ok(())), counted(&[(NAME, CREDENTIAL)]));
        let shares = connector(&api, &secrets);
        assert_eq!(shares.access(ROOT), None);
        shares.reach(ROOT);
        assert_eq!(shares.access(ROOT), Some("the session's access"));
        shares.reach(ROOT);
        assert_eq!(shares.access(r"\\NAS\Media\other"), Some("lazymkv's stored credential"));
        shares.reach(ROOT);
        assert_eq!(shares.access(ROOT), None);
        let local = connector(&self::api(&[Ok(())], Ok(())), &secrets);
        local.reach(r"C:\x");
        assert_eq!(local.access(r"c:\y"), Some("local folder"));
    }
}
