//! The pure security rules of design parts 3.2 to 3.5 and P6: the security descriptors of the mutex, the pipe and the
//! data folder, the verdict on the token at the other end of the pipe, the environment a guarded child gets, the
//! production names and the tests' own names. Compiled and tested on every system; `platform::win` applies them.

use std::ffi::{OsStr, OsString};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::{ConnectError, TaskKind, UserStartError, READ_EXECUTE};

/// The SID (security identifier) of the LocalSystem account (design part 3.5). Def: T3-2. Use: T3-2, T3-11.
pub const SYSTEM_SID: &str = "S-1-5-18";
/// The SID of the built-in Administrators group (design parts 3.3, 3.5). Def: T3-2. Use: T3-2, T3-3.
pub const ADMINISTRATORS_SID: &str = "S-1-5-32-544";
/// The SID of the high mandatory integrity level, an elevated token's level (design part 3.4). Def: T3-2.
/// Use: T3-2, T3-11.
pub const HIGH_INTEGRITY_SID: &str = "S-1-16-12288";
/// The engine mutex's security descriptor in SDDL (Security Descriptor Definition Language): owner Administrators,
/// full access for SYSTEM and Administrators only (design part 3.3, Ruling W5). Def: T3-2. Use: T3-2.
pub const MUTEX_SDDL: &str = "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)";

/// The pipe's descriptor: read and write for `owner_sid` and SYSTEM only, under a high mandatory label that refuses
/// reads and writes from a lower level (design part 3.4, P6). Def: T3-2. Use: T3-11.
pub fn pipe_sddl(owner_sid: &str) -> String {
    format!("D:P(A;;GRGW;;;{owner_sid})(A;;GRGW;;;SY)S:(ML;;NWNR;;;HI)")
}

/// The rights a second start of the desktop app gets on the show event: to set it (EVENT_MODIFY_STATE) and to read who
/// owns it (READ_CONTROL). The right to wait on it (SYNCHRONIZE) is left out on purpose: each signal ends one wait, so
/// a program that could wait would take signals away from the app, whose window then would not open.
/// Def: the desktop app's shell, task 4. Use: `show_event_sddl`, `win::signal_app`.
pub(crate) const SHOW_EVENT_RIGHTS: u32 = 0x2_0002;

/// The descriptor of the event that asks the running desktop app to show its window (its design, part 7.1): owner
/// Administrators, full access for SYSTEM and Administrators, and `SHOW_EVENT_RIGHTS` for `owner_sid`, whose programs
/// without raised rights the medium label lets in. None of them can change the event's list or owner.
/// Def: the desktop app's shell, task 4. Use: `win::AppInstance`.
pub fn show_event_sddl(owner_sid: &str) -> String {
    format!("O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;{SHOW_EVENT_RIGHTS:#x};;;{owner_sid})S:(ML;;NW;;;ME)")
}

/// The descriptor of the event by which Setup tells the desktop app to end (the installer's tasks, TS-R12): owner
/// Administrators, full access for SYSTEM and Administrators, and nothing for any other.
/// Def: the installer's tasks, task 3. Use: `win::AppInstance`.
pub fn close_event_sddl() -> &'static str {
    "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)"
}

/// The descriptor of the task `kind` in Task Scheduler (the desktop app's design, part 7.1): owner Administrators,
/// since an owner can change the list (Ruling SH-E15), and full access for SYSTEM and Administrators. `user_sid`, whose
/// programs without raised rights start the app through its task, may read and start that one, which includes ending
/// it. The engine's task the user may only read, so that no such program can end the engine in the middle of a disc
/// (Ruling SH-E16). Def: the desktop app's shell, task 5. Use: `tasks::task_xml`, `TaskSet::install`.
pub fn task_sddl(kind: TaskKind, user_sid: &str) -> String {
    let rights = match kind {
        TaskKind::Engine => "GR",
        TaskKind::App => "GRGX",
    };
    format!("O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;{rights};;;{user_sid})")
}

/// The descriptor of lazymkv's folder in Task Scheduler (the installer's design, part 6.5): owner Administrators, full
/// access for SYSTEM and Administrators, and read and execute for `user_sid`, whose programs without raised rights
/// start the app through its task there. They can make, change and remove nothing in it. What is made in it inherits
/// the list, unless it gets one of its own. Def: the installer's tasks, task 1. Use: the same, task 2.
pub fn tasks_folder_sddl(user_sid: &str) -> String {
    format!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;{user_sid})")
}

/// The data folder's access list: protected from the parent's, inherited by everything below, full control for
/// SYSTEM and Administrators, read for `reader_sid` (design part 3.5, Ruling W6). Def: T3-2. Use: T3-3, T3-24.
pub fn folder_sddl(reader_sid: &str) -> String {
    format!("D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;{reader_sid})")
}

/// The run folder's access list, which `scripts/engine-task.ps1` sets on `C:\lazymkv\run`: the data folder's, with
/// read and execute for `owner_sid` instead of read, so that `lazymkvctl share-login` starts from a Command Prompt that
/// is not elevated (OR-3; the owner's ruling "Add execute" of 2026-12-14 on whole-branch review C1). Execute adds no
/// write right, and the owner's account could already read, and so copy and run, every program there.
/// Def: OR-3. Use: OR-3.
pub fn run_folder_sddl(owner_sid: &str) -> String {
    format!("D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;{owner_sid})")
}

/// Whether `owner_sid` may own the data folder: Administrators or SYSTEM, compared exactly (design part 3.5).
/// Def: T3-2. Use: T3-3.
pub fn owner_allowed(owner_sid: &str) -> bool {
    owner_sid == ADMINISTRATORS_SID || owner_sid == SYSTEM_SID
}

/// One entry of an access list as `win::token` reads it. An entry that neither allows nor forbids plainly has no rights
/// and no account here, since each type lays them out in its own way.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct AclEntry {
    /// The entry's type: `PLAIN_ALLOW`, `PLAIN_DENY` or another.
    pub(crate) kind: u8,
    /// The entry's inheritance flags.
    pub(crate) flags: u8,
    /// The rights the entry allows or denies.
    pub(crate) mask: u32,
    /// The SID the entry names, in its string form.
    pub(crate) sid: String,
}

/// winnt.h's `ACCESS_ALLOWED_ACE_TYPE`, a plain entry that allows.
pub(crate) const PLAIN_ALLOW: u8 = 0;
/// winnt.h's `ACCESS_DENIED_ACE_TYPE`, a plain entry that forbids.
pub(crate) const PLAIN_DENY: u8 = 1;
/// What any account may have in lazymkv's own folders: to read and to run, also as Windows' general rights
/// `GENERIC_READ` and `GENERIC_EXECUTE`, which stand in an entry for what is made later.
const HARMLESS: u32 = READ_EXECUTE | 0x8000_0000 | 0x2000_0000;

/// What is wrong with the access list `list` of one of lazymkv's own folders or of something in it, as the words that
/// follow its path; None when nothing is (the folder safety design, part 2; FS-6). No account but Administrators and
/// SYSTEM may have a right beyond `HARMLESS`, by whichever plain entry: an inherited one, one of its own, or one that
/// only says what is made below gets. The first such account is named. `list` is None when there is no list at all.
/// Def: the folder safety design. Use: `win::folder`.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn list_fault(list: Option<&[AclEntry]>) -> Option<String> {
    let Some(list) = list else {
        return Some("has no access list, so every program can change it".to_string());
    };
    list.iter().find_map(|entry| match entry.kind {
        PLAIN_ALLOW if entry.mask & !HARMLESS != 0 && !owner_allowed(&entry.sid) => {
            Some(format!("can be changed by {}, which is neither Administrators nor SYSTEM", entry.sid))
        }
        PLAIN_ALLOW | PLAIN_DENY => None,
        _ => Some("has an access list that can't be judged".to_string()),
    })
}

/// A token's elevation type (design part 3.2): `Default` has no linked token (UAC, User Account Control, off, or a
/// service or Secure Shell (SSH) logon), `Full` is the elevated half of a split token, `Limited` the filtered half.
/// Def: T3-2. Use: T3-2, T3-7.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ElevationType {
    /// A token with no linked token, elevated or not.
    Default,
    /// The elevated half of a split token, whose linked token is the filtered half.
    Full,
    /// The filtered half of a split token, whose linked token is the elevated half.
    Limited,
}

/// What lazymkv reads from a token (design parts 3.2, 3.4): the user's SID string, whether the token is elevated, its
/// elevation type, its integrity level's SID string, and whether it has a linked token (Ruling T3-2-c).
/// Def: T3-2. Use: T3-2, T3-7, T3-11, T3-12, T3-23.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenFacts {
    /// The SID of the token's user, in its string form `S-1-5-...`.
    pub user_sid: String,
    /// Whether the token is elevated.
    pub elevated: bool,
    /// The token's elevation type.
    pub elevation_type: ElevationType,
    /// The SID of the token's mandatory integrity level, in its string form `S-1-16-...`.
    pub integrity_sid: String,
    /// Whether the token has a linked token (Ruling T3-2-c).
    pub linked: bool,
}

/// The verdict on the process at the other end of the pipe (design parts 3.3, 3.4; P6): another user is refused
/// first, then a token that is not elevated. Only `user_sid` and `elevated` are read. Def: T3-2. Use: T3-11, T3-12.
pub fn token_verdict(peer: &TokenFacts, own_user_sid: &str) -> Result<(), &'static str> {
    if peer.user_sid != own_user_sid {
        Err("its user differs from this process's user")
    } else if !peer.elevated {
        Err("its token is not elevated")
    } else {
        Ok(())
    }
}

/// The SID of the user behind a process (AP-R1), from the facts of its token and of its linked token. With Windows'
/// Administrator protection on, a raised program runs as a hidden account of its own, and only its linked token names
/// the user. So for the raised half of a split token it is the linked token's account, if that token is not raised
/// itself, and in every other case the process's own. Only `user_sid`, `elevated` and `elevation_type` are read.
/// Def: Administrator protection, task 1. Use: `win::real_user_sid`.
pub fn user_behind<'a>(own: &'a TokenFacts, linked: Option<&'a TokenFacts>) -> &'a str {
    let raised_half = own.elevated && own.elevation_type == ElevationType::Full;
    match linked {
        Some(linked) if raised_half && !linked.elevated => &linked.user_sid,
        _ => &own.user_sid,
    }
}

/// The verdict on a process the start of SC-2 relies on, the desktop shell's or the new one: `NotTheUser` when its
/// token's user is not `own_user_sid` or its session is not `own_session`, then `Raised` when its token is elevated.
/// Only `user_sid` and `elevated` are read of the facts. Def: the engine step's task 3. Use: `win::user_start`.
pub fn lowered_verdict(
    peer: &TokenFacts,
    peer_session: u32,
    own_user_sid: &str,
    own_session: u32,
) -> Result<(), UserStartError> {
    if peer.user_sid != own_user_sid || peer_session != own_session {
        Err(UserStartError::NotTheUser)
    } else if peer.elevated {
        Err(UserStartError::Raised)
    } else {
        Ok(())
    }
}

/// The `ConnectError` of the pipe client's failed open with OS code `raw_os_error` (design part 9.6; Ruling W11):
/// `ERROR_FILE_NOT_FOUND` (2) is NotRunning; `ERROR_ACCESS_DENIED` (5) is NotElevated when this process is not
/// elevated, else Refused; any other code, `ERROR_PIPE_BUSY` (231) after the one wait among them, is Refused.
/// Def: T3-12. Use: T3-12.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn connect_error(raw_os_error: i32, own_elevated: bool) -> ConnectError {
    match raw_os_error {
        2 => ConnectError::NotRunning,
        5 if !own_elevated => ConnectError::NotElevated,
        _ => ConnectError::Refused,
    }
}

/// The engine's pipe (design part 3.3, ARCH-16). Only the binaries use it. Def: T3-2. Use: T3-12, T3-23.
pub const PIPE_NAME: &str = r"\\.\pipe\lazymkv";
/// The engine's mutex, in the namespace every logon session shares (design part 3.3, ARCH-16). Only the binaries use
/// it. Def: T3-2. Use: T3-23.
pub const MUTEX_NAME: &str = r"Global\lazymkv-engine";

/// The names one desktop app at a time goes by (its design, part 7.1): the first two in the namespace of the user's own
/// logon session. Tests and the trial program have names of their own. Def: the desktop app's shell, task 4. Use: the
/// same, task 9.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNames {
    /// The mutex the running app holds.
    pub mutex: String,
    /// The event that asks it to show its window.
    pub show_event: String,
    /// The event by which Setup tells it to end. All sessions share it, since Setup may run in another one than the app
    /// (TS-R11).
    pub close_event: String,
}

impl AppNames {
    /// The names of the released app.
    pub fn release() -> AppNames {
        AppNames {
            mutex: r"Local\lazymkv-app".into(),
            show_event: r"Local\lazymkv-app-show".into(),
            close_event: r"Global\lazymkv-app-close".into(),
        }
    }
}

/// The names Windows defines for a logon session: the only ones of the engine's environment a guarded child inherits
/// (review round 1 of pull request 3 (V1)). Their values come from the engine's own environment, which
/// `HKCU\Environment` and `Volatile Environment` shape (`USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, `TMP` and
/// PATH's user part), so a non-elevated process of the owner can still choose where an elevated child that follows
/// one of them reads or writes; building the values from HKLM and the token is left for later, the deferred item V1
/// extends in docs/phase2/engine.md (the round's final review (W1)). `SystemRoot` and `windir` alone are right already:
/// the engine takes them from Windows as it starts (`win::set_windows_folder_variables`). Def: PR #14 review round 1
/// (V1). Use: PR #14 review round 1 (V1).
pub const CHILD_ENV_NAMES: [&str; 31] = [
    "SystemRoot",
    "windir",
    "SystemDrive",
    "ComSpec",
    "PATHEXT",
    "PATH",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "PROCESSOR_IDENTIFIER",
    "PROCESSOR_LEVEL",
    "PROCESSOR_REVISION",
    "COMPUTERNAME",
    "ProgramData",
    "ALLUSERSPROFILE",
    "PUBLIC",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "CommonProgramFiles",
    "CommonProgramFiles(x86)",
    "CommonProgramW6432",
    "USERPROFILE",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "USERNAME",
    "USERDOMAIN",
    "TEMP",
    "TMP",
];

/// Whether `name` is one of `CHILD_ENV_NAMES`, ignoring ASCII case; a name that is not valid UTF-8 is not.
fn kept(name: &OsStr) -> bool {
    name.to_str().is_some_and(|name| CHILD_ENV_NAMES.iter().any(|kept| kept.eq_ignore_ascii_case(name)))
}

/// The environment a guarded child gets: the pairs of `inherited` whose name is valid UTF-8 and equals a name of
/// `CHILD_ENV_NAMES` ignoring ASCII case, in their order and with their own spelling, then `extra` in its order, so
/// that where `extra` names a kept variable again, std's later `env` wins. Every other name is dropped, `=C:`-style
/// entries among them. This is design part 3.5's rule, "if a non-elevated process could write there, it could choose
/// what the engine runs", applied to the children's environment (review round 1 of pull request 3 (V1)): Windows
/// builds the elevated engine's environment over HKCU's Environment, which a non-elevated process of the owner can
/// write, and an option variable there (JAVA_TOOL_OPTIONS, FFREPORT, MKVTOOLNIX_OPTIONS) could choose what an
/// elevated tool loads or where it writes. A list of the names kept, not of the names dropped, since makemkvcon is
/// closed source and the Java runtime, Qt and .NET read vendor variables nobody lists.
/// Def: PR #14 review round 1 (V1). Use: PR #14 review round 1 (V1).
pub fn child_environment<I: IntoIterator<Item = (OsString, OsString)>>(
    inherited: I,
    extra: &[(String, String)],
) -> Vec<(OsString, OsString)> {
    let mut environment: Vec<(OsString, OsString)> = inherited.into_iter().filter(|(name, _)| kept(name)).collect();
    environment.extend(extra.iter().map(|(name, value)| (OsString::from(name), OsString::from(value))));
    environment
}

/// The variables the desktop app removes from its own environment: every one of `names` that is not in
/// `CHILD_ENV_NAMES`. It is `child_environment`'s rule for the app itself, whose libraries read variables that a
/// program without raised rights can set for it. Only the names that start with `=` stay as well: they are Windows' own
/// entries, such as `=C:`, the current folder of a drive, and std may panic when it is asked to remove one.
/// Def: the desktop app's shell, task 4. Use: `win::prepare_process`.
pub fn names_to_drop(names: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let windows_own = |name: &OsStr| name.as_encoded_bytes().starts_with(b"=");
    names.into_iter().filter(|name| !kept(name) && !windows_own(name)).collect()
}

/// The count `test_name` appends, process-wide, from 0.
static NEXT_TEST_NAME: AtomicU32 = AtomicU32::new(0);

/// A name for one test's pipe, mutex or credential prefix that no other test and no running engine uses (Global
/// Constraints): `lazymkv-test-<tag>-<process id>-<n>`, `n` from a process-wide `AtomicU32` that starts at 0. `tag`
/// is a short lower-case word with no backslash. Def: T3-2. Use: T3-2, T3-4, T3-11 to T3-14, T3-23.
pub fn test_name(tag: &str) -> String {
    let n = NEXT_TEST_NAME.fetch_add(1, Ordering::Relaxed);
    format!("lazymkv-test-{tag}-{}-{n}", std::process::id())
}

/// Whether `text` can be MakeMKV's key: 1 to 128 printable ASCII characters without a space. Only such a text is
/// copied from the user's part of the registry (AP-R10).
/// Def: Administrator protection, task 5. Use: `win::WinHost`.
pub fn is_key_text(text: &str) -> bool {
    (1..=128).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "S-1-5-21-1000-2000-3000-1001";
    const OTHER: &str = "S-1-5-21-1000-2000-3000-1002";
    const OTHER_USER: Result<(), &str> = Err("its user differs from this process's user");

    fn peer(user_sid: &str, elevated: bool, elevation_type: ElevationType) -> TokenFacts {
        TokenFacts {
            user_sid: user_sid.to_string(),
            elevated,
            elevation_type,
            // S-1-16-8192 is the medium level a non-elevated process runs at.
            integrity_sid: if elevated { HIGH_INTEGRITY_SID } else { "S-1-16-8192" }.to_string(),
            linked: true,
        }
    }

    #[test]
    fn the_pipe_descriptor_grants_the_owner_and_system_read_and_write_with_a_high_label() {
        assert_eq!(pipe_sddl(OWN), "D:P(A;;GRGW;;;S-1-5-21-1000-2000-3000-1001)(A;;GRGW;;;SY)S:(ML;;NWNR;;;HI)");
    }

    #[test]
    fn the_folder_descriptor_is_protected_and_inherited() {
        assert_eq!(
            folder_sddl(OWN),
            "D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FR;;;S-1-5-21-1000-2000-3000-1001)"
        );
    }

    /// OR-3, the owner's ruling on review C1: the run folder's list is the data folder's with execute added for the
    /// owner, and nothing else changed.
    #[test]
    fn the_run_folder_descriptor_adds_execute_for_the_owner() {
        assert_eq!(
            run_folder_sddl(OWN),
            "D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;S-1-5-21-1000-2000-3000-1001)"
        );
    }

    /// The user may read the folder in Task Scheduler and start what is in it, and make, change and remove nothing
    /// there. The owner is named, since an owner can change the list.
    #[test]
    fn the_descriptor_of_the_tasks_folder_names_its_owner_and_lets_the_user_only_read() {
        assert_eq!(
            tasks_folder_sddl(OWN),
            "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FRFX;;;S-1-5-21-1000-2000-3000-1001)"
        );
    }

    #[test]
    fn only_administrators_and_system_may_own_the_data_folder() {
        assert!(owner_allowed("S-1-5-32-544"));
        assert!(owner_allowed("S-1-5-18"));
        assert!(!owner_allowed(OWN));
        assert!(!owner_allowed("S-1-5-32-545")); // the Users group
        assert!(!owner_allowed(""));
    }

    fn entry(kind: u8, flags: u8, mask: u32, sid: &str) -> AclEntry {
        AclEntry { kind, flags, mask, sid: sid.to_string() }
    }

    fn changed_by(sid: &str) -> Option<String> {
        Some(format!("can be changed by {sid}, which is neither Administrators nor SYSTEM"))
    }

    /// The `FA` and `FR` of SDDL.
    const ALL: u32 = 0x001F_01FF;
    const READ: u32 = 0x0012_0089;
    const USERS: &str = "S-1-5-32-545";
    const CREATOR_OWNER: &str = "S-1-3-0";

    #[test]
    fn the_list_that_lazymkv_sets_has_no_fault() {
        // As `folder_sddl` has them, on the folder and as a file in it inherits them.
        for flags in [0x03, 0x10] {
            let list = [(SYSTEM_SID, ALL), (ADMINISTRATORS_SID, ALL), (OWN, READ)];
            assert_eq!(list_fault(Some(&list.map(|(sid, mask)| entry(PLAIN_ALLOW, flags, mask, sid)))), None);
        }
    }

    #[test]
    fn others_may_have_no_right_but_to_read_and_to_run() {
        // To list or read, to read the two kinds of attributes, to run, to read the list and to wait; then the general
        // rights to read and to run.
        let harmless = [0x1, 0x8, 0x20, 0x80, 0x2_0000, 0x10_0000, 0x8000_0000, 0x2000_0000];
        for sid in [OWN, OTHER, USERS, "S-1-1-0", CREATOR_OWNER] {
            for right in (0..32).map(|bit| 1u32 << bit) {
                // Its own, for what is made in a folder too, for that alone, and inherited.
                for flags in [0, 0x03, 0x0B, 0x10, 0x1B] {
                    let expected = if harmless.contains(&right) { None } else { changed_by(sid) };
                    let list = [entry(PLAIN_ALLOW, flags, right, sid)];
                    assert_eq!(list_fault(Some(&list)), expected, "{sid} {right:#x} {flags:#x}");
                    let with_reading = [entry(PLAIN_ALLOW, flags, right | READ, sid)];
                    assert_eq!(list_fault(Some(&with_reading)), expected, "{sid} {right:#x} {flags:#x}");
                }
            }
            let all_harmless = harmless.iter().fold(0, |all, right| all | right);
            assert_eq!(list_fault(Some(&[entry(PLAIN_ALLOW, 0, all_harmless, sid)])), None);
        }
    }

    #[test]
    fn administrators_and_system_may_have_every_right() {
        let list = [ADMINISTRATORS_SID, SYSTEM_SID].map(|sid| entry(PLAIN_ALLOW, 0x03, u32::MAX, sid));
        assert_eq!(list_fault(Some(&list)), None);
    }

    #[test]
    fn no_list_is_a_fault_and_an_empty_one_is_none() {
        assert_eq!(list_fault(None).as_deref(), Some("has no access list, so every program can change it"));
        assert_eq!(list_fault(Some(&[])), None);
    }

    /// An entry that forbids is passed over and makes up for none that allows.
    #[test]
    fn an_entry_that_forbids_changes_nothing() {
        let forbids = entry(PLAIN_DENY, 0, u32::MAX, OWN);
        assert_eq!(list_fault(Some(std::slice::from_ref(&forbids))), None);
        assert_eq!(list_fault(Some(&[forbids, entry(PLAIN_ALLOW, 0, ALL, OWN)])), changed_by(OWN));
    }

    #[test]
    fn an_entry_of_another_type_cannot_be_judged() {
        for kind in 2..=u8::MAX {
            let list = [entry(PLAIN_ALLOW, 0, ALL, SYSTEM_SID), entry(kind, 0, 0, "")];
            assert_eq!(list_fault(Some(&list)).as_deref(), Some("has an access list that can't be judged"), "{kind}");
        }
    }

    #[test]
    fn the_first_account_with_too_much_is_named() {
        let list = [(OWN, READ), (USERS, ALL), (OTHER, ALL)].map(|(sid, mask)| entry(PLAIN_ALLOW, 0, mask, sid));
        assert_eq!(list_fault(Some(&list)), changed_by(USERS));
    }

    #[test]
    fn a_peer_of_another_user_is_refused_before_its_elevation_is_read() {
        assert_eq!(token_verdict(&peer(OTHER, false, ElevationType::Limited), OWN), OTHER_USER);
        assert_eq!(token_verdict(&peer(OTHER, true, ElevationType::Full), OWN), OTHER_USER);
        assert_eq!(token_verdict(&peer(SYSTEM_SID, true, ElevationType::Default), OWN), OTHER_USER);
    }

    #[test]
    fn a_peer_of_the_same_user_without_elevation_is_refused() {
        assert_eq!(token_verdict(&peer(OWN, false, ElevationType::Limited), OWN), Err("its token is not elevated"));
    }

    #[test]
    fn an_elevated_peer_of_the_same_user_passes() {
        assert_eq!(token_verdict(&peer(OWN, true, ElevationType::Full), OWN), Ok(()));
        // An SSH session's elevated token has no linked token.
        assert_eq!(token_verdict(&peer(OWN, true, ElevationType::Default), OWN), Ok(()));
    }

    /// AP-R1.
    #[test]
    fn the_user_behind_a_raised_process_is_the_one_of_its_ordinary_half() {
        use ElevationType::{Default, Full, Limited};
        let ordinary = peer(OTHER, false, Limited);
        let raised = peer(OTHER, true, Full);
        // The hidden account of Administrator protection, and a raised program as it always was.
        assert_eq!(user_behind(&peer(OWN, true, Full), Some(&ordinary)), OTHER);
        assert_eq!(user_behind(&peer(OWN, true, Full), Some(&peer(OWN, false, Limited))), OWN);
        // An ordinary program is the user, though its linked token names the hidden account.
        assert_eq!(user_behind(&peer(OWN, false, Limited), Some(&raised)), OWN);
        // Over SSH, and a linked token that is raised itself.
        assert_eq!(user_behind(&peer(OWN, true, Default), None), OWN);
        assert_eq!(user_behind(&peer(OWN, true, Full), Some(&raised)), OWN);
    }

    /// SC-2: a process of another user or session is refused before its elevation is read; a raised one of the same
    /// user and session is refused as raised; an ordinary one passes.
    #[test]
    fn only_an_ordinary_process_of_the_same_user_and_session_passes_the_lowered_check() {
        let verdict = |facts: TokenFacts, session| lowered_verdict(&facts, session, OWN, 1).map_err(|e| e.to_string());
        let other_user = Err(UserStartError::NotTheUser.to_string());
        assert_eq!(verdict(peer(OTHER, false, ElevationType::Limited), 1), other_user);
        assert_eq!(verdict(peer(OTHER, true, ElevationType::Full), 1), other_user);
        assert_eq!(verdict(peer(OWN, false, ElevationType::Limited), 0), other_user);
        assert_eq!(verdict(peer(OWN, true, ElevationType::Full), 1), Err(UserStartError::Raised.to_string()));
        assert_eq!(verdict(peer(OWN, true, ElevationType::Default), 1), Err(UserStartError::Raised.to_string()));
        assert_eq!(verdict(peer(OWN, false, ElevationType::Limited), 1), Ok(()));
        assert_eq!(verdict(peer(OWN, false, ElevationType::Default), 1), Ok(()));
    }

    #[test]
    fn access_denied_is_not_elevated_only_when_this_process_is_not() {
        assert_eq!(connect_error(5, false), ConnectError::NotElevated);
        assert_eq!(connect_error(5, true), ConnectError::Refused);
    }

    #[test]
    fn file_not_found_is_not_running_and_any_other_error_is_refused() {
        assert_eq!(connect_error(2, true), ConnectError::NotRunning);
        assert_eq!(connect_error(2, false), ConnectError::NotRunning);
        for code in [231, 109, 87, 1326] {
            assert_eq!(connect_error(code, true), ConnectError::Refused, "{code}");
            assert_eq!(connect_error(code, false), ConnectError::Refused, "{code}");
        }
    }

    #[test]
    fn test_names_differ_within_a_process_and_carry_the_tag_and_pid() {
        let (first, second) = (test_name("pipe"), test_name("pipe"));
        let prefix = format!("lazymkv-test-pipe-{}-", std::process::id());
        assert_ne!(first, second);
        assert!(first.starts_with(&prefix), "{first}");
        assert!(second.starts_with(&prefix), "{second}");
        assert!(first[prefix.len()..].parse::<u32>().is_ok(), "{first}");
    }

    /// `pairs` as the environment pairs `child_environment` takes and gives.
    fn pairs(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs.iter().map(|(name, value)| (OsString::from(name), OsString::from(value))).collect()
    }

    /// Review round 1 of pull request 3 (V1).
    #[test]
    fn the_child_environment_keeps_windows_own_variables_whatever_their_case() {
        let inherited = pairs(&[
            ("Path", "p"),
            ("SYSTEMROOT", "s"),
            ("windir", "w"),
            ("TEMP", "t"),
            ("userprofile", "u"),
            ("ProgramFiles(x86)", "x"),
        ]);
        assert_eq!(child_environment(inherited.clone(), &[]), inherited);
    }

    /// Review round 1 of pull request 3 (V1): a name the list does not hold is dropped, however like a listed one it
    /// looks.
    #[test]
    fn the_child_environment_drops_every_variable_it_does_not_name() {
        let inherited = pairs(&[
            ("JAVA_TOOL_OPTIONS", "-agentpath:x"),
            ("_JAVA_OPTIONS", "x"),
            ("JDK_JAVA_OPTIONS", "x"),
            ("OPENJ9_JAVA_OPTIONS", "x"),
            ("JAVA_HOME", "x"),
            ("CLASSPATH", "x"),
            ("FFREPORT", "file=x"),
            ("MKVTOOLNIX_OPTIONS", "--redirect-output x"),
            ("MTX_OPTIONS", "x"),
            ("MKVMERGE_OPTIONS", "x"),
            ("MKVMERGE_DEBUG", "x"),
            ("QT_PLUGIN_PATH", "x"),
            ("COR_PROFILER_PATH", "x"),
            ("PATH_EXTRA", "x"),
            ("=C:", "C:\\"),
            ("PATH", "p"),
        ]);
        assert_eq!(child_environment(inherited, &[]), pairs(&[("PATH", "p")]));
    }

    /// Review round 1 of pull request 3 (V1): `Spawn::env` comes after what is kept, so where it names a kept variable
    /// again, std's later `env` wins.
    #[test]
    fn a_spawns_own_variables_come_after_the_kept_ones() {
        let extra = [
            ("LAZYMKV_TEST_HELPER".to_string(), "print-env".to_string()),
            ("TEMP".to_string(), "mine".to_string()),
        ];
        assert_eq!(
            child_environment(pairs(&[("TEMP", "t"), ("FOO", "f")]), &extra),
            pairs(&[("TEMP", "t"), ("LAZYMKV_TEST_HELPER", "print-env"), ("TEMP", "mine")])
        );
    }

    /// R5-code-38: on Windows the worker's thread count reaches it only through `Spawn::env`; an inherited value is
    /// dropped, so a variable the owner set for the engine never sizes the worker's pool.
    #[test]
    fn rten_num_threads_reaches_the_child_only_through_the_spawns_own_variables() {
        let inherited = || pairs(&[("RTEN_NUM_THREADS", "8"), ("PATH", "p")]);
        let extra = [("RTEN_NUM_THREADS".to_string(), "3".to_string())];
        assert_eq!(child_environment(inherited(), &extra), pairs(&[("PATH", "p"), ("RTEN_NUM_THREADS", "3")]));
        assert_eq!(child_environment(inherited(), &[]), pairs(&[("PATH", "p")]));
    }

    /// The desktop app has raised rights: a program without them may ask it to show its window, and may neither change
    /// the event nor take it over.
    #[test]
    fn an_ordinary_program_of_the_user_may_only_signal() {
        assert_eq!(
            show_event_sddl("S-1-5-21-1"),
            "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x20002;;;S-1-5-21-1)S:(ML;;NW;;;ME)"
        );
    }

    /// Setup, which has raised rights, ends the app; no program without them may (TS-R12).
    #[test]
    fn only_a_raised_program_may_end_the_app() {
        assert_eq!(close_event_sddl(), "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)");
    }

    #[test]
    fn only_windows_own_variables_stay() {
        let names = ["Path", "GPUI_DISABLE_DIRECT_COMPOSITION", "SystemRoot", "RUST_LOG"].map(OsString::from);
        assert_eq!(names_to_drop(names), ["GPUI_DISABLE_DIRECT_COMPOSITION", "RUST_LOG"].map(OsString::from));
    }

    /// MakeMKV's key is one word of printable ASCII, and nothing else is copied as one (AP-R10). All made up.
    #[test]
    fn only_a_plain_text_counts_as_a_key() {
        for text in ["T-abc_123@XYZ".to_string(), "a".repeat(128)] {
            assert!(is_key_text(&text), "{text:?}");
        }
        for text in ["".to_string(), "a".repeat(129), "T abc".to_string(), "T-ü".to_string(), "T-a\n".to_string()] {
            assert!(!is_key_text(&text), "{text:?}");
        }
    }

    /// Windows keeps the current folder of each drive, and more, in entries whose name starts with `=`.
    #[test]
    fn windows_entries_that_start_with_an_equals_sign_are_left_alone() {
        assert_eq!(names_to_drop(["=C:", "=::", "=ExitCode"].map(OsString::from)), Vec::<OsString>::new());
    }

    #[test]
    fn the_production_names_are_the_designs() {
        assert_eq!(PIPE_NAME, r"\\.\pipe\lazymkv");
        assert_eq!(MUTEX_NAME, r"Global\lazymkv-engine");
        let app = AppNames {
            mutex: r"Local\lazymkv-app".into(),
            show_event: r"Local\lazymkv-app-show".into(),
            close_event: r"Global\lazymkv-app-close".into(),
        };
        assert_eq!(AppNames::release(), app);
        assert_eq!(MUTEX_SDDL, "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)");
        assert_eq!((SYSTEM_SID, ADMINISTRATORS_SID, HIGH_INTEGRITY_SID), ("S-1-5-18", "S-1-5-32-544", "S-1-16-12288"));
    }
}
