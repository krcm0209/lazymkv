//! This PC, as `lazymkvctl setup` sees it (the installer's design, part 5.6): `ThisPc` reads which Windows it is, whose
//! account this program, its user and the desktop have, lazymkv's tasks, its folders and which of its programs run. It
//! tells the app to end, starts the engine's task, runs a program as the user, deletes the stored passwords, and waits
//! for the end of a program. What decides something is read from Windows or the machine's part of the registry, never
//! from the environment, which a program without raised rights can set for a raised one. The user's own folder alone
//! comes from there, or under Administrator protection from the user's variables, and nothing is done in it.

use std::fs;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::core::PWSTR;
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, ERROR_NONE_MAPPED, ERROR_SUCCESS,
};
use windows_sys::Win32::Security::Authorization::ConvertStringSidToSidW;
use windows_sys::Win32::Security::{LookupAccountNameW, PSID};
use windows_sys::Win32::System::RemoteDesktop::{
    WTSDomainName, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName, WTS_CURRENT_SERVER_HANDLE, WTS_INFO_CLASS,
};
use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};

use super::creds::CredentialStore;
use super::folder::{
    hold_app_folder, hold_data_folder, look_at_app_folder, look_at_data_folder, program_data, registry_folder,
};
use super::host::{WinHost, CURRENT_VERSION_KEY};
use super::mutex::look_up_account;
use super::task_service::Service;
use super::tasks::{schtasks, system_folder};
use super::user_start::user_variables;
use super::{
    close_app, last_error, machine_registry_text, own_session, own_token, real_user_sid, sid_string, until_nul, wide,
    LocalMemory,
};
use crate::security::AppNames;
use crate::setup::{running_among, AccountName, HeldFolder, Running, SetupPc, TaskThere, WindowsKind};
use crate::shares::drive_letter;
use crate::tasks::{run_as_user, TaskSet};
use crate::{native_user_starter, Host, RunError, TaskKind, UserSpawn};

/// The key below `HKEY_LOCAL_MACHINE` whose value `CurrentBuildNumber` is the build of this Windows.
const WINDOWS_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
/// The key with the machine's own variables, among them `PROCESSOR_ARCHITECTURE`.
const MACHINE_ENVIRONMENT_KEY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
/// The key whose value `ComputerName` is the name that this PC has now, which is the domain of its own accounts.
const COMPUTER_NAME_KEY: &str = r"SYSTEM\CurrentControlSet\Control\ComputerName\ActiveComputerName";

/// This PC. Def: the installer's tasks, task 5. Use: `lazymkvctl setup`.
pub struct ThisPc {
    /// The names of lazymkv's tasks.
    tasks: TaskSet,
    /// The moment from which `now` counts.
    since: Instant,
}

impl ThisPc {
    /// This PC with the released app's tasks.
    pub fn new() -> ThisPc {
        ThisPc { tasks: TaskSet::release(), since: Instant::now() }
    }
}

impl SetupPc for ThisPc {
    fn raised(&self) -> bool {
        own_token().is_ok_and(|token| token.elevated)
    }

    fn windows(&self) -> WindowsKind {
        WindowsKind {
            build: machine_registry_text(WINDOWS_KEY, "CurrentBuildNumber").and_then(|build| build.parse().ok()),
            processor: machine_registry_text(MACHINE_ENVIRONMENT_KEY, "PROCESSOR_ARCHITECTURE"),
        }
    }

    fn own_sid(&self) -> Result<String, String> {
        own_token().map(|token| token.user_sid).map_err(|error| error.to_string())
    }

    fn user_sid(&self) -> Result<String, String> {
        real_user_sid().map_err(|error| error.to_string())
    }

    /// The desktop's own program is not asked, since Windows may not let another account look at it (TS-R14).
    fn signed_in_sid(&self) -> Option<String> {
        let session = own_session().ok()?;
        let name = session_text(session, WTSUserName).filter(|name| !name.is_empty())?;
        let domain = session_text(session, WTSDomainName)?;
        account_sid(&format!(r"{domain}\{name}")).ok()?
    }

    /// An account of this PC goes by its name alone, as Windows shows it at sign-in, and any other as `DOMAIN\name`.
    fn account(&self, sid: &str) -> AccountName {
        let Some(sid) = read_sid(sid) else { return AccountName::Unknown };
        match look_up_account(sid.0) {
            Ok((domain, name)) => {
                let this_pc = machine_registry_text(COMPUTER_NAME_KEY, "ComputerName").unwrap_or_default();
                let plain = domain.is_empty() || domain.eq_ignore_ascii_case(&this_pc);
                AccountName::Named(if plain { name } else { format!(r"{domain}\{name}") })
            }
            Err(ERROR_NONE_MAPPED) => AccountName::Gone,
            Err(_) => AccountName::Unknown,
        }
    }

    fn tasks(&self) -> Result<Vec<TaskThere>, String> {
        self.tasks.there(&Service, &account_sid, &|| {
            let user = real_user_sid().ok()?;
            let name = full_name(&user)?;
            Some((user, name))
        })
    }

    fn program_folder(&self) -> Option<PathBuf> {
        registry_folder(CURRENT_VERSION_KEY, "ProgramFilesDir").map(|folder| folder.join("lazymkv"))
    }

    fn data_folder(&self) -> Option<PathBuf> {
        program_data()
    }

    fn app_folder(&self) -> Option<PathBuf> {
        program_data().map(|data| data.with_file_name("lazymkv-app"))
    }

    /// `menu-remove` finds the folder by the same variable: it gets this program's own, or under Administrator
    /// protection the user's (`user_start::start_lowered`). The user's counts only when it begins with a drive letter,
    /// since a raised program looks there, and that is never to be a network path.
    fn user_folder(&self) -> Option<PathBuf> {
        const LOCAL: &str = "LOCALAPPDATA";
        let local = if real_user_sid().ok()? == own_token().ok()?.user_sid {
            PathBuf::from(std::env::var_os(LOCAL)?)
        } else {
            let (_, value) = user_variables()?.into_iter().find(|(name, _)| name.eq_ignore_ascii_case(LOCAL))?;
            drive_letter(&value)?;
            value.into()
        };
        local.is_absolute().then(|| local.join("lazymkv"))
    }

    fn own_program(&self) -> Result<PathBuf, String> {
        std::env::current_exe().map_err(|error| format!("this program has no name: {error}"))
    }

    fn ordinary_may_change(&self, path: &Path) -> bool {
        let gone = fs::symlink_metadata(path).is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        !gone && WinHost::new().user_writable(path)
    }

    fn look_at_folder(&self, path: &Path) -> Result<(), String> {
        look_at_data_folder(path)
    }

    fn look_at_app_folder(&self, path: &Path) -> Result<(), String> {
        look_at_app_folder(path)
    }

    fn hold_folder(&self, path: &Path) -> Result<Option<HeldFolder>, String> {
        hold_data_folder(path)
    }

    fn hold_app_folder(&self, path: &Path) -> Result<Option<HeldFolder>, String> {
        hold_app_folder(path)
    }

    fn running(&self) -> Result<Running, String> {
        let own = self.own_program()?;
        let own = own.file_name().unwrap_or_default().to_string_lossy();
        running_among(&WinHost::new().running_processes(), &own)
    }

    fn close_app(&self) -> Result<bool, String> {
        close_app(&AppNames::release())
    }

    fn start_engine(&self) -> Result<(), String> {
        self.tasks.start(TaskKind::Engine, &schtasks).map_err(|error| match error {
            RunError::Missing => "Task Scheduler does not have it".to_string(),
            RunError::Failed(detail) => detail,
        })
    }

    fn as_user(&self, program: &Path, args: &[&str], most: Duration) -> Result<Option<i32>, String> {
        let spawn = UserSpawn {
            program: program.to_path_buf(),
            args: args.iter().map(|argument| argument.to_string()).collect(),
            env: Vec::new(),
            cwd: system_folder()?,
        };
        run_as_user(&*native_user_starter(), &spawn, most)
    }

    fn forget_passwords(&self) -> Result<(), String> {
        CredentialStore::new().clear().map(drop)
    }

    /// The program is opened at once, so that its number can't come to mean another one.
    fn when_ended(&self, pid: u32, then: Box<dyn FnOnce() + Send>) -> Result<bool, String> {
        // SAFETY: OpenProcess takes no pointer; a null result is checked before the handle is owned.
        let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if raw.is_null() {
            let error = io::Error::last_os_error();
            // So Windows answers for a number that no program has.
            if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                return Ok(false);
            }
            return Err(format!("the program {pid} could not be opened: {error}"));
        }
        // SAFETY: `raw` is the open handle OpenProcess just returned, which nothing else owns.
        let program = unsafe { OwnedHandle::from_raw_handle(raw) };
        let wait = move || {
            // SAFETY: the handle is open for the whole call, which the closure owns.
            unsafe { WaitForSingleObject(program.as_raw_handle(), INFINITE) };
            // Also when the wait failed: a waiting `setup stop` must not outlive Setup.
            then();
        };
        let started = thread::Builder::new().name("lazymkv-setup-watch".into()).spawn(wait);
        started.map(|_| true).map_err(|error| format!("no thread for the wait: {error}"))
    }

    fn now(&self) -> Duration {
        self.since.elapsed()
    }

    fn unix(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
    }

    fn pause(&self, time: Duration) {
        thread::sleep(time);
    }
}

/// The SID that `text` writes, such as `S-1-5-18`. None when it is none.
fn read_sid(text: &str) -> Option<LocalMemory> {
    let text = wide(text);
    let mut sid: PSID = null_mut();
    // SAFETY: `text` is NUL-terminated and outlives the call; the call writes the SID it allocates with LocalAlloc to
    // `sid`.
    let read = unsafe { ConvertStringSidToSidW(text.as_ptr(), &mut sid) };
    // The SID in a binding whose address is never taken, checked before it is owned.
    let sid = sid;
    (read != 0 && !sid.is_null()).then(|| LocalMemory(sid))
}

/// The account `sid` as `DOMAIN\name`. None when Windows gives it no name.
fn full_name(sid: &str) -> Option<String> {
    let (domain, name) = look_up_account(read_sid(sid)?.0).ok()?;
    Some(format!(r"{domain}\{name}"))
}

/// The SID of the account `name`, such as `DOMAIN\name`. None when Windows says that there is no such account, and Err
/// with its code when it can't tell.
fn account_sid(name: &str) -> Result<Option<String>, u32> {
    let name = wide(name);
    let (mut size, mut domain_length, mut kind) = (0u32, 0u32, 0);
    // SAFETY: `name` is NUL-terminated and outlives the call; null buffers with lengths 0 ask only for the lengths,
    // which the call writes.
    let sized = unsafe {
        LookupAccountNameW(null(), name.as_ptr(), null_mut(), &mut size, null_mut(), &mut domain_length, &mut kind)
    };
    match last_error() {
        // The call cannot succeed without buffers, and then its last error would mean nothing.
        _ if sized != 0 => return Err(ERROR_SUCCESS),
        ERROR_INSUFFICIENT_BUFFER => {}
        ERROR_NONE_MAPPED => return Ok(None),
        code => return Err(code),
    }
    // Whole `u32`s, as which the parts of a SID are read.
    let mut sid = vec![0u32; (size as usize).div_ceil(size_of::<u32>()).max(1)];
    let mut domain = vec![0u16; domain_length.max(1) as usize];
    (size, domain_length) = ((sid.len() * size_of::<u32>()) as u32, domain.len() as u32);
    // SAFETY: as above; `sid` holds the `size` bytes and `domain` the `domain_length` units passed with them, and the
    // call writes at most that much to each.
    let found = unsafe {
        LookupAccountNameW(
            null(),
            name.as_ptr(),
            sid.as_mut_ptr().cast(),
            &mut size,
            domain.as_mut_ptr(),
            &mut domain_length,
            &mut kind,
        )
    };
    if found == 0 {
        return Err(last_error());
    }
    let text = sid_string(sid.as_mut_ptr().cast());
    text.map(Some).map_err(|error| error.raw_os_error().map_or(ERROR_SUCCESS, |code| code as u32))
}

/// What Windows says of the session `session`: `what` is one of the kinds that are a text, such as the name of the user
/// who is signed in, which is empty when nobody is. None when Windows does not say.
fn session_text(session: u32, what: WTS_INFO_CLASS) -> Option<String> {
    let (mut text, mut bytes): (PWSTR, u32) = (null_mut(), 0);
    // SAFETY: the handle stands for this PC's own server; the call writes the address of the text that it allocates to
    // `text` and its size in bytes to `bytes`, both of which outlive it.
    let read =
        unsafe { WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, session, what, &mut text, &mut bytes) };
    // Both in bindings whose address is never taken, the text checked before it is owned.
    let (text, bytes) = (text, bytes);
    if read == 0 || text.is_null() {
        return None;
    }
    let text = SessionMemory(text);
    // SAFETY: the call wrote `bytes` bytes of UTF-16 text there, which live until `text` drops at the end of this
    // function.
    let units = unsafe { std::slice::from_raw_parts(text.0, bytes as usize / size_of::<u16>()) };
    String::from_utf16(until_nul(units)).ok()
}

/// A text that `WTSQuerySessionInformationW` allocated, freed with `WTSFreeMemory` on drop.
struct SessionMemory(PWSTR);

impl Drop for SessionMemory {
    fn drop(&mut self) {
        // SAFETY: the value holds the non-null pointer that the call allocated; it is freed once, here.
        unsafe { WTSFreeMemory(self.0.cast()) };
    }
}

/// CI's Windows runner has raised rights from the start, and its account is one of the PC's own. No test prints an
/// account.
#[cfg(test)]
mod tests {
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{channel, RecvTimeoutError};

    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::System::RemoteDesktop::WTSWinStationName;

    use super::*;
    use crate::security::SYSTEM_SID;
    use crate::testutil::{ci_factor, reg_query};
    use crate::win::tasks::{system_folder, tests::Trial};

    fn own() -> String {
        own_token().unwrap().user_sid
    }

    /// This process's account as `DOMAIN\name`.
    fn own_name() -> String {
        full_name(&own()).expect("this process's account has a name")
    }

    #[test]
    fn this_windows_and_its_processor_are_told() {
        let windows = ThisPc::new().windows();
        // GitHub's Windows is a server, of which this is the build of 2022.
        assert!(windows.build.is_some_and(|build| build >= 20_348), "{windows:?}");
        assert_eq!(windows.processor.as_deref(), Some("AMD64"));
        let folder = reg_query(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion", "ProgramFilesDir").unwrap();
        assert_eq!(ThisPc::new().program_folder(), Some(PathBuf::from(folder).join("lazymkv")));
    }

    #[test]
    fn the_folders_of_the_engine_and_the_app_are_beside_each_other() {
        let pc = ThisPc::new();
        let (data, app) = (pc.data_folder().unwrap(), pc.app_folder().unwrap());
        assert_eq!((data.parent(), app.file_name()), (app.parent(), Some("lazymkv-app".as_ref())));
        assert_ne!(data, app);
    }

    /// With Administrator protection off, as in CI, this process's own variable names the folder.
    #[test]
    fn the_users_folder_is_in_their_local_application_data() {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("Windows sets it"));
        assert!(ThisPc::new().user_folder() == Some(local.join("lazymkv")), "the folder is another one");
    }

    /// CI's runner has no desktop of a user, so it sees a reason; a PC with one runs the program.
    #[test]
    fn a_program_runs_as_the_user_or_the_reason_is_told() {
        let program = system_folder().unwrap().join("cmd.exe");
        let ended = ThisPc::new().as_user(&program, &["/d", "/c", "exit 7"], Duration::from_secs(30) * ci_factor());
        match ended {
            Ok(code) => assert_eq!(code, Some(7)),
            Err(reason) => assert!(!reason.starts_with("the start failed"), "{reason}"),
        }
    }

    #[test]
    fn an_account_has_a_name_or_is_gone() {
        let pc = ThisPc::new();
        let own = own();
        assert!(pc.own_sid().is_ok_and(|sid| sid == own) && pc.raised());
        // AP-R1, where Administrator protection is off, as in CI.
        assert!(pc.user_sid().is_ok_and(|sid| sid == own), "the user is another account than the process's own");
        let AccountName::Named(name) = pc.account(&own) else { panic!("this process's account has no name") };
        assert!(!name.is_empty() && !name.contains('\\'), "it is no account of this PC, or its name has the PC's");
        let AccountName::Named(system) = pc.account(SYSTEM_SID) else { panic!("Windows' own account has no name") };
        assert!(system.contains('\\'), "{system}");
        assert_eq!(pc.account("S-1-5-21-1-2-3-4"), AccountName::Gone);
        assert_eq!(pc.account("no number"), AccountName::Unknown);
    }

    #[test]
    fn a_name_leads_to_its_account() {
        assert!(account_sid(&own_name()) == Ok(Some(own())), "the name of this process's account leads elsewhere");
        assert_eq!(account_sid("lazymkv-no-such-account"), Ok(None));
    }

    /// Whether the session has a user depends on how the tests are started. The call itself is tried with a text that
    /// every Windows has: its session 0 has a name.
    #[test]
    fn an_account_is_signed_in_when_the_session_has_a_user() {
        let services = session_text(0, WTSWinStationName);
        assert!(services.as_deref().is_some_and(|name| name.eq_ignore_ascii_case("services")), "{services:?}");
        assert_eq!(session_text(987_654, WTSUserName), None, "there is no such session");
        let user = session_text(own_session().unwrap(), WTSUserName).is_some_and(|name| !name.is_empty());
        let signed_in = ThisPc::new().signed_in_sid();
        assert_eq!(signed_in.is_some(), user);
        assert!(signed_in.is_none_or(|sid| sid == own()), "another account is signed in here");
    }

    /// Windows may have written the account's number for the name when it took the second task, so this shows that such
    /// a task has its user, and `a_name_leads_to_its_account` that a name is looked up.
    #[test]
    fn the_user_of_a_task_is_found_by_number_and_by_name() {
        let trial = Trial::protected();
        let pc = ThisPc { tasks: trial.tasks.set.clone(), ..ThisPc::new() };
        assert_eq!(pc.tasks(), Ok(Vec::new()));
        trial.make_engine("--no-window".into());
        trial.make_earlier_of(&own_name());
        let tasks = pc.tasks().unwrap();
        let names: Vec<&str> = tasks.iter().map(|task| task.name.as_str()).collect();
        let set = &trial.tasks.set;
        assert_eq!(names, [&format!(r"{}\engine", set.folder), set.earlier.as_ref().unwrap()]);
        for task in &tasks {
            assert!(task.user_sid.as_ref() == Some(&own()), "{} has another user", task.name);
            assert!(!task.other_data_folder, "{}", task.name);
        }
    }

    #[test]
    fn what_is_not_there_can_be_changed_by_nobody() {
        let pc = ThisPc::new();
        let scratch = Scratch::new("setup-change");
        assert!(pc.ordinary_may_change(&scratch.0), "proves nothing: the test's folder is not the user's");
        assert!(!pc.ordinary_may_change(&scratch.0.join("absent")));
        assert!(!pc.ordinary_may_change(&scratch.0.join("absent").join("bin")));
        assert!(!pc.ordinary_may_change(&system_folder().unwrap()));
    }

    /// A program that runs until its standard input ends. It is ended when the test is over, also when that fails.
    struct Stand(Child);

    impl Stand {
        /// The copy `program` of Windows' command prompt, or that itself.
        fn start(program: &Path) -> Stand {
            let mut command = Command::new(program);
            command.arg("/D").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
            Stand(command.spawn().expect("the command prompt starts"))
        }

        /// Ends it.
        fn end(&mut self) {
            drop(self.0.stdin.take());
            self.0.wait().unwrap();
        }
    }

    impl Drop for Stand {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn command_prompt() -> PathBuf {
        system_folder().unwrap().join("cmd.exe")
    }

    /// Whether `running` says within `bound` that an engine runs, or that none does. Other tests start programs of the
    /// same name for a moment.
    fn engine_is(there: bool, bound: Duration) -> bool {
        let pc = ThisPc::new();
        while pc.running().unwrap().engine != there {
            if pc.now() > bound {
                return false;
            }
            pc.pause(Duration::from_millis(50));
        }
        true
    }

    #[test]
    fn a_program_with_the_engines_name_runs_until_it_ends() {
        let bound = Duration::from_secs(20) * ci_factor();
        let scratch = Scratch::new("setup-running");
        let program = scratch.0.join("lazymkv-engine.exe");
        fs::copy(command_prompt(), &program).unwrap();
        let mut stand = Stand::start(&program);
        assert!(engine_is(true, Duration::ZERO), "a program that has started is in the list");
        stand.end();
        assert!(engine_is(false, bound), "it is still in the list");
    }

    #[test]
    fn the_end_of_a_program_is_told_once_it_has_come() {
        let bound = Duration::from_secs(20) * ci_factor();
        let mut stand = Stand::start(&command_prompt());
        let (ended, wait) = channel();
        let then = Box::new(move || ended.send(()).unwrap());
        assert_eq!(ThisPc::new().when_ended(stand.0.id(), then), Ok(true));
        assert_eq!(wait.recv_timeout(Duration::from_millis(500)), Err(RecvTimeoutError::Timeout), "it still runs");
        stand.end();
        assert_eq!(wait.recv_timeout(bound), Ok(()));
    }

    #[test]
    fn a_program_that_is_not_there_can_not_be_watched() {
        // Windows gives no process this number.
        let never = Box::new(|| panic!("nothing ended"));
        assert_eq!(ThisPc::new().when_ended(0xFFFF_FFFC, never), Ok(false));
    }

    #[test]
    fn an_engine_without_a_task_is_not_started() {
        let trial = Trial::protected();
        let pc = ThisPc { tasks: trial.tasks.set.clone(), ..ThisPc::new() };
        assert_eq!(pc.start_engine(), Err("Task Scheduler does not have it".to_string()));
    }
}
