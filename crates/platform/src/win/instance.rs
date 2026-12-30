//! The desktop app's own process (its design, part 7.1): what it does first, that only one runs in a logon session, how
//! a second start asks the first to show its window, how Setup tells it to end, and how a start without raised rights
//! asks for them.
//!
//! The running app has raised rights and other programs of the same user have not. So the mutex and the events are
//! owned by Administrators, which such a program can neither forge nor change, and a start that finds something else
//! under one of the names does not use it.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_HANDLE,
};
use windows_sys::Win32::Storage::FileSystem::READ_CONTROL;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows_sys::Win32::System::LibraryLoader::{
    SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_APPLICATION_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Threading::{CreateEventW, OpenEventW, OpenMutexW, SetEvent, EVENT_MODIFY_STATE};
use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::mutex::administrators_own;
use super::{
    came, fail_critical_errors, last_error, pass_front_on, real_user_sid, set_windows_folder_variables, wide,
    Descriptor, EngineMutex, Listener, MutexRefusal,
};
use crate::security::{close_event_sddl, names_to_drop, show_event_sddl, AppNames, SHOW_EVENT_RIGHTS};

/// How long `signal_app` waits before it looks for the app again.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// Makes this process safe to run with raised rights (the desktop app's design, part 7.1). It is the first call in
/// `main`: it removes variables from the process's own environment, which is only safe while no other thread runs, and
/// what runs before it still sees them. The variables that `names_to_drop` names go, since any program of the user can
/// set them. Libraries come only from the system folder and the program's own (`keep_libraries_to_known_folders`).
/// Windows' critical-error box is off, as in the engine (`fail_critical_errors`).
///
/// The user's environment can also hold another `SystemRoot` and `windir`, so both are taken from Windows, as in the
/// engine (`set_windows_folder_variables`; Ruling SH-E20).
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub fn prepare_process() {
    for name in names_to_drop(std::env::vars_os().map(|(name, _)| name)) {
        std::env::remove_var(name);
    }
    set_windows_folder_variables();
    keep_libraries_to_known_folders();
    fail_critical_errors();
}

/// From here on this process loads libraries only from the system folder and the program's own, never by way of PATH
/// or the current folder. Def: the desktop app's shell, task 4. Use: `prepare_process`, lazymkvctl's `main`, which
/// Setup starts with raised rights.
pub fn keep_libraries_to_known_folders() {
    // SAFETY: the call takes flags only. It fails only for flags that Windows does not know, and it knows both since
    // Windows 8.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR) };
}

/// The one running desktop app of a logon session: it holds the mutex and listens for its two events. Dropping it ends
/// and joins the listening threads, then frees the names. On quitting it is dropped first: until then a second start's
/// signal is taken, that start ends, and nothing opens. `on_show` and `on_close` run on threads that the drop waits
/// for, so they must neither drop this value nor wait for the thread that drops it.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub struct AppInstance {
    // Dropped in this order, so that no other app starts while this one still takes signals.
    _listener: Listener,
    /// None when there is no event that ends the app: another program holds its name, or Windows refused it.
    closing: Option<Closing>,
    _mutex: EngineMutex,
}

/// The listening for the event that ends the app. The event is kept here too: its listener ends once it came, and the
/// name stays for as long as the app does.
struct Closing {
    _listener: Listener,
    _event: Arc<OwnedHandle>,
}

/// Why `AppInstance::take` did not take the names. Def: the desktop app's shell, task 4. Use: the same, task 9.
#[derive(Debug)]
pub enum InstanceRefusal {
    /// Another desktop app runs in this session.
    Running,
    /// Something that is not the desktop app holds the name of the mutex or of the show event. The name of the event
    /// that ends the app is no reason to refuse (`AppInstance::can_be_closed`).
    NameTaken,
    /// Windows refused for another reason.
    Os(io::Error),
}

impl AppInstance {
    /// Takes `names`, which needs raised rights. From then on `on_show` is called for each signal of `signal_app`, on
    /// the instance's own thread, perhaps before this returns; signals that come while it runs become one call.
    /// `on_close` is called once, on another thread of its own, when `close_app` ends the app. Nothing that is wrong
    /// with that event keeps the app from starting (TS-R12): see `can_be_closed`.
    /// Def: the desktop app's shell, task 4. Use: the same, task 9.
    pub fn take(
        names: &AppNames,
        on_show: Box<dyn Fn() + Send>,
        on_close: Box<dyn FnOnce() + Send>,
    ) -> Result<AppInstance, InstanceRefusal> {
        let mutex = EngineMutex::take(&names.mutex).map_err(|refusal| match refusal {
            MutexRefusal::EngineRunning => InstanceRefusal::Running,
            MutexRefusal::Squatter { .. } => InstanceRefusal::NameTaken,
            MutexRefusal::Os(error) => InstanceRefusal::Os(error),
        })?;
        let show = show_event(&names.show_event)?;
        let listen = move |stop: &OwnedHandle| {
            while came(stop, &show) {
                on_show();
            }
        };
        let listener = Listener::start("lazymkv-show", listen).map_err(InstanceRefusal::Os)?;
        let closing = close_event(&names.close_event).and_then(|event| {
            let event = Arc::new(event);
            let seen = Arc::clone(&event);
            let listen = move |stop: &OwnedHandle| {
                if came(stop, &seen) {
                    on_close();
                }
            };
            let listener = Listener::start("lazymkv-close", listen).ok()?;
            Some(Closing { _listener: listener, _event: event })
        });
        Ok(AppInstance { _listener: listener, closing, _mutex: mutex })
    }

    /// Whether `close_app` can end this app. It cannot when another program holds the event's name, or when Windows did
    /// not give the event or the thread that waits for it.
    /// Def: the installer's tasks, task 3. Use: the same.
    pub fn can_be_closed(&self) -> bool {
        self.closing.is_some()
    }
}

/// The show event `name`, made with `show_event_sddl` of the user behind this process (`real_user_sid`); one wait takes
/// one signal. An event that is already there is used only when Administrators own it: an earlier app made it, and a
/// program that had it open kept it.
fn show_event(name: &str) -> Result<OwnedHandle, InstanceRefusal> {
    let user = real_user_sid().map_err(InstanceRefusal::Os)?;
    let descriptor = Descriptor::from_sddl(&show_event_sddl(&user)).map_err(InstanceRefusal::Os)?;
    let attributes = descriptor.attributes();
    let name = wide(name);
    // SAFETY: the attributes point at `descriptor`, which outlives the call; the name is NUL-terminated and outlives it
    // too. The event resets itself after a wait and is not set.
    let handle = unsafe { CreateEventW(&attributes, 0, 0, name.as_ptr()) };
    let code = last_error();
    if handle.is_null() {
        return Err(match code {
            // An event that refuses even raised rights, or something that is no event.
            ERROR_ACCESS_DENIED | ERROR_INVALID_HANDLE => InstanceRefusal::NameTaken,
            _ => InstanceRefusal::Os(io::Error::from_raw_os_error(code as i32)),
        });
    }
    // SAFETY: `handle` is the open event CreateEventW just returned, which nothing else owns.
    let event = unsafe { OwnedHandle::from_raw_handle(handle) };
    if code == ERROR_ALREADY_EXISTS && !administrators_own(event.as_raw_handle()) {
        return Err(InstanceRefusal::NameTaken);
    }
    Ok(event)
}

/// The event `name` that ends the app, made with `close_event_sddl`. It stays set once it is, so that every app that
/// waits for it ends, one in each session. One that is already there is used only when Administrators own it, as the
/// app of another session made it. An app of another session that was told to end and hangs keeps it set, so until that
/// one is gone an app that starts ends at once. None when something else holds the name, or Windows gives no event.
fn close_event(name: &str) -> Option<OwnedHandle> {
    let descriptor = Descriptor::from_sddl(close_event_sddl()).ok()?;
    let attributes = descriptor.attributes();
    let name = wide(name);
    // SAFETY: the attributes point at `descriptor`, which outlives the call; the name is NUL-terminated and outlives it
    // too. The event resets only by hand and is not set.
    let handle = unsafe { CreateEventW(&attributes, 1, 0, name.as_ptr()) };
    let code = last_error();
    if handle.is_null() {
        return None;
    }
    // SAFETY: `handle` is the open event CreateEventW just returned, which nothing else owns.
    let event = unsafe { OwnedHandle::from_raw_handle(handle) };
    let theirs = code == ERROR_ALREADY_EXISTS && !administrators_own(event.as_raw_handle());
    (!theirs).then_some(event)
}

/// Tells every desktop app under `names`, in any session, to end, which needs raised rights. False when there is no
/// such event, so no app listens. An event that Administrators do not own is left alone, and is an Err.
/// Def: the installer's tasks, task 3. Use: the same, task 6.
pub fn close_app(names: &AppNames) -> Result<bool, String> {
    let failed = |code: u32| format!("the event that ends lazymkv: {}", io::Error::from_raw_os_error(code as i32));
    let name = wide(&names.close_event);
    // SAFETY: the name is NUL-terminated and outlives the call; a null result is checked below.
    let raw = unsafe { OpenEventW(EVENT_MODIFY_STATE | READ_CONTROL, 0, name.as_ptr()) };
    if raw.is_null() {
        return match last_error() {
            ERROR_FILE_NOT_FOUND => Ok(false),
            code => Err(failed(code)),
        };
    }
    // SAFETY: `raw` is the open event OpenEventW just returned, which nothing else owns; it closes as it drops.
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    if !administrators_own(event.as_raw_handle()) {
        return Err("another program holds the name by which Setup ends lazymkv".into());
    }
    // SAFETY: the event is open with the right to set it for the whole call.
    if unsafe { SetEvent(event.as_raw_handle()) } == 0 {
        return Err(failed(last_error()));
    }
    Ok(true)
}

/// Asks the running desktop app to show its window, and lets it come to the front. True once it is asked. While no app
/// is there it looks again every 50 ms until `wait` is over, then gives false; with a `wait` of zero it looks once.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub fn signal_app(names: &AppNames, wait: Duration) -> bool {
    let start = Instant::now();
    loop {
        if app_runs(&names.mutex) && signal(&names.show_event) {
            return true;
        }
        match wait.checked_sub(start.elapsed()) {
            Some(left) if !left.is_zero() => std::thread::sleep(left.min(LOOK_AGAIN)),
            _ => return false,
        }
    }
}

/// Whether an app holds the mutex `name`, as far as a second start can tell, which may have no raised rights. The show
/// event alone does not tell: every program of the user may open it, and one that keeps it open keeps it there after
/// the app has ended, when nobody listens any more. Without raised rights nobody may open an app's mutex, so Windows'
/// refusal counts as a yes here.
fn app_runs(name: &str) -> bool {
    held_by_app(name).unwrap_or_else(|code| code == ERROR_ACCESS_DENIED)
}

/// Whether Administrators own the mutex `name`, which no program without raised rights can bring about. Err is Windows'
/// code when the mutex cannot be opened, also when there is none. An app's mutex refuses no program that has raised
/// rights. So to one of those ERROR_ACCESS_DENIED says that something else took the name.
/// Def: the desktop app's engine part, task 4. Use: `app_runs`, `DesktopApp`.
pub(crate) fn held_by_app(name: &str) -> Result<bool, u32> {
    let name = wide(name);
    // SAFETY: the name is NUL-terminated and outlives the call; a null result is checked below.
    let raw = unsafe { OpenMutexW(READ_CONTROL, 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(last_error());
    }
    // SAFETY: `raw` is the open mutex OpenMutexW just returned, which nothing else owns; it closes as it drops.
    let mutex = unsafe { OwnedHandle::from_raw_handle(raw) };
    Ok(administrators_own(mutex.as_raw_handle()))
}

/// Sets the show event `name` when Administrators own it; false when it is not there, is another's or cannot be set.
fn signal(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: the name is NUL-terminated and outlives the call; a null result is checked below.
    let raw = unsafe { OpenEventW(SHOW_EVENT_RIGHTS, 0, name.as_ptr()) };
    if raw.is_null() {
        return false;
    }
    // SAFETY: `raw` is the open event OpenEventW just returned, which nothing else owns; it closes as it drops.
    let event = unsafe { OwnedHandle::from_raw_handle(raw) };
    if !administrators_own(event.as_raw_handle()) {
        return false;
    }
    pass_front_on();
    // SAFETY: the event is open with the right to set it for the whole call.
    unsafe { SetEvent(event.as_raw_handle()) != 0 }
}

/// What became of `raise_self`. Def: the desktop app's shell, task 4. Use: the same, task 9.
#[derive(Debug)]
pub enum Raise {
    /// The program was started again with raised rights.
    Started,
    /// The user said No to Windows' question.
    Declined,
    /// Windows could not ask or start it.
    Failed(io::Error),
}

/// Starts this same program file once more with raised rights and `arguments`, a command line's text after the
/// program. Windows asks the user first, and this returns once it is answered. The new process starts in the program's
/// own folder, not in whatever folder this one was started in.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub fn raise_self(arguments: &str) -> Raise {
    let program = match std::env::current_exe() {
        Ok(program) => program,
        Err(error) => return Raise::Failed(error),
    };
    let folder = wide(program.parent().unwrap_or(&program));
    let (verb, file, arguments) = (wide("runas"), wide(&program), wide(arguments));
    let mut start = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The call returns only when the start is over, since this process may end right after it, and it shows no box
        // of its own for an error.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: arguments.as_ptr(),
        lpDirectory: folder.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    let form = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
    // Microsoft's page on ShellExecuteExW asks for COM, since the call may pass the start on to a COM component.
    // SAFETY: the reserved pointer is null, as it must be. A refusal, below zero, means that this thread already has
    // COM in its other form; it is then neither needed nor given back.
    let com = unsafe { CoInitializeEx(null(), form) } >= 0;
    // SAFETY: `start` is a whole SHELLEXECUTEINFOW with its own size in `cbSize`; its four texts are NUL-terminated and
    // outlive the call; every pointer the mask does not name is null.
    let raised = match unsafe { ShellExecuteExW(&mut start) } {
        0 => refused(io::Error::last_os_error()),
        _ => Raise::Started,
    };
    if com {
        // SAFETY: this thread's CoInitializeEx above succeeded, and this is its one counterpart.
        unsafe { CoUninitialize() };
    }
    raised
}

/// The meaning of Windows' error for a start that did not happen.
fn refused(error: io::Error) -> Raise {
    if error.raw_os_error() == Some(ERROR_CANCELLED as i32) {
        Raise::Declined
    } else {
        Raise::Failed(error)
    }
}

/// CI's Windows runner has raised rights from the start. So what an ordinary program may do is read from the event's
/// list here, and `raise_self`, which would start this test program again, is left to the trial by hand.
#[cfg(test)]
pub(crate) mod tests {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::process::Command;
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError};

    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::Foundation::{FreeLibrary, WAIT_FAILED, WAIT_TIMEOUT};
    use windows_sys::Win32::Security::Authorization::SE_KERNEL_OBJECT;
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, EVENT_ALL_ACCESS};

    use super::*;
    use crate::security::{test_name, ADMINISTRATORS_SID, SYSTEM_SID};
    use crate::testutil::{ci_factor, within};
    use crate::win::folder::{windows_folder, WINDOWS_FOLDER};
    use crate::win::resist::as_ordinary_user;
    use crate::win::{own_token, read_handle};

    /// The longest wait for something that must happen.
    fn limit() -> Duration {
        Duration::from_secs(5) * ci_factor()
    }

    /// Names that no other test and no app uses.
    pub(crate) fn names() -> AppNames {
        let name = |tag| format!(r"Local\{}", test_name(tag));
        let close_event = format!(r"Global\{}", test_name("app-close"));
        AppNames { mutex: name("app"), show_event: name("app-show"), close_event }
    }

    /// An app under `names`, and its calls of `on_show`.
    fn app(names: &AppNames) -> (AppInstance, Receiver<()>) {
        let (sender, shown) = mpsc::channel();
        let on_show = Box::new(move || {
            let _ = sender.send(());
        });
        (AppInstance::take(names, on_show, Box::new(|| {})).expect("the names are free"), shown)
    }

    /// An app under `names`, and its calls of `on_close`.
    fn app_that_tells(names: &AppNames) -> (AppInstance, Receiver<()>) {
        let (sender, closed) = mpsc::channel();
        let on_close = Box::new(move || {
            let _ = sender.send(());
        });
        (AppInstance::take(names, Box::new(|| {}), on_close).expect("the names are free"), closed)
    }

    /// Why `names` cannot be taken.
    fn refusal(names: &AppNames) -> InstanceRefusal {
        AppInstance::take(names, Box::new(|| {}), Box::new(|| {})).err().expect("the names are taken")
    }

    /// The event `name`, made as another program of the user would: owned by the user.
    fn users_event(name: &str) -> OwnedHandle {
        let user = own_token().unwrap().user_sid;
        let descriptor =
            Descriptor::from_sddl(&format!("O:{user}D:P(A;;GA;;;{user})(A;;GA;;;SY)(A;;GA;;;BA)")).unwrap();
        let attributes = descriptor.attributes();
        let name = wide(name);
        // SAFETY: the attributes point at `descriptor`, which outlives the call; the name is NUL-terminated.
        let event = unsafe { CreateEventW(&attributes, 0, 0, name.as_ptr()) };
        assert!(!event.is_null(), "CreateEventW: {}", io::Error::last_os_error());
        // SAFETY: `event` is the open event CreateEventW just returned, which nothing else owns.
        unsafe { OwnedHandle::from_raw_handle(event) }
    }

    /// The event `name` with the list and the owner that Windows gives by itself.
    fn plain_event(name: &str) -> OwnedHandle {
        let name = wide(name);
        // SAFETY: the name is NUL-terminated and outlives the call; no attributes are passed.
        let event = unsafe { CreateEventW(null(), 1, 0, name.as_ptr()) };
        assert!(!event.is_null(), "CreateEventW: {}", io::Error::last_os_error());
        // SAFETY: `event` is the open event CreateEventW just returned, which nothing else owns.
        unsafe { OwnedHandle::from_raw_handle(event) }
    }

    /// The event `name`, opened as a second start opens it.
    fn opened(name: &str) -> OwnedHandle {
        let name = wide(name);
        // SAFETY: the name is NUL-terminated and outlives the call.
        let event = unsafe { OpenEventW(SHOW_EVENT_RIGHTS, 0, name.as_ptr()) };
        assert!(!event.is_null(), "OpenEventW: {}", io::Error::last_os_error());
        // SAFETY: `event` is the open event OpenEventW just returned, which nothing else owns.
        unsafe { OwnedHandle::from_raw_handle(event) }
    }

    #[test]
    fn a_second_app_is_told_that_one_runs() {
        let names = names();
        let (_app, _shown) = app(&names);
        assert!(matches!(refusal(&names), InstanceRefusal::Running));
    }

    #[test]
    fn a_drop_ends_the_thread_and_frees_the_names() {
        let names = names();
        for _ in 0..2 {
            let (app, _shown) = app(&names);
            within(limit(), move || drop(app));
        }
    }

    #[test]
    fn each_signal_reaches_the_running_app() {
        let names = names();
        let (_app, shown) = app(&names);
        for _ in 0..2 {
            assert!(signal_app(&names, Duration::ZERO));
            assert_eq!(shown.recv_timeout(limit()), Ok(()));
        }
        assert_eq!(shown.recv_timeout(Duration::from_millis(200)), Err(RecvTimeoutError::Timeout), "one call too many");
    }

    #[test]
    fn without_an_app_a_signal_gives_up_after_its_wait() {
        let start = Instant::now();
        let wait = Duration::from_millis(300);
        assert!(!signal_app(&names(), wait));
        assert!(start.elapsed() >= wait, "it gave up after {:?}", start.elapsed());
    }

    #[test]
    fn a_signal_waits_for_an_app_that_is_still_starting() {
        let names = names();
        let seen = names.clone();
        let second = std::thread::spawn(move || signal_app(&seen, Duration::from_secs(2) * ci_factor()));
        std::thread::sleep(Duration::from_millis(300));
        let (_app, shown) = app(&names);
        assert_eq!(shown.recv_timeout(limit()), Ok(()));
        assert!(second.join().unwrap());
    }

    /// The mutex is the app's own, so only the event's owner stands against the signal.
    #[test]
    fn an_event_of_the_user_is_neither_signalled_nor_used() {
        let names = names();
        let mutex = EngineMutex::take(&names.mutex).ok().expect("the name is free");
        let event = users_event(&names.show_event);
        assert!(app_runs(&names.mutex));
        assert!(!signal_app(&names, Duration::from_millis(100)));
        // SAFETY: the event is open; a wait of 0 ms only tests it.
        assert_eq!(unsafe { WaitForSingleObject(event.as_raw_handle(), 0) }, WAIT_TIMEOUT, "the event was set");
        drop(mutex);
        assert!(matches!(refusal(&names), InstanceRefusal::NameTaken));
        drop(event);
        app(&names);
    }

    #[test]
    fn something_else_under_a_name_is_no_app() {
        let names = names();
        let other = users_event(&names.mutex);
        assert!(matches!(refusal(&names), InstanceRefusal::NameTaken));
        assert!(!signal_app(&names, Duration::ZERO));
        drop(other);
        let _mutex = EngineMutex::take(&names.show_event).ok().expect("the name is free");
        assert!(matches!(refusal(&names), InstanceRefusal::NameTaken));
    }

    /// Any program of the user can do this: a second start must then start the app instead of taking it for running.
    #[test]
    fn an_event_kept_open_after_the_app_ended_is_not_signalled() {
        let names = names();
        let (first, _shown) = app(&names);
        let kept = opened(&names.show_event);
        drop(first);
        assert!(!signal_app(&names, Duration::ZERO));
        // The next app uses it.
        let (_app, shown) = app(&names);
        assert!(signal_app(&names, Duration::ZERO));
        assert_eq!(shown.recv_timeout(limit()), Ok(()));
        drop(kept);
    }

    /// The user's rights are written out here, so that a change of `SHOW_EVENT_RIGHTS` cannot widen them unseen.
    #[test]
    fn the_event_lets_an_ordinary_program_of_the_user_only_signal() {
        const GENERIC_ALL: u32 = 0x1000_0000;
        const SET_AND_READ_OWNER: u32 = 0x2_0002;
        let user = real_user_sid().unwrap();
        let names = names();
        let (_app, _shown) = app(&names);
        let read = read_handle(opened(&names.show_event).as_raw_handle(), SE_KERNEL_OBJECT).unwrap();
        assert_eq!(read.owner, ADMINISTRATORS_SID);
        // The kernel may hold GA as the event's own rights. Type 0 is an allow entry.
        let mapped = |mask| if mask == GENERIC_ALL { EVENT_ALL_ACCESS } else { mask };
        let entries: Vec<(u8, u32, &str)> =
            read.entries.iter().map(|entry| (entry.kind, mapped(entry.mask), entry.sid.as_str())).collect();
        assert!(
            entries
                == [
                    (0, EVENT_ALL_ACCESS, SYSTEM_SID),
                    (0, EVENT_ALL_ACCESS, ADMINISTRATORS_SID),
                    (0, SET_AND_READ_OWNER, user.as_str())
                ],
            "the event's list is not the one of show_event_sddl"
        );
    }

    /// `opened` asks for those rights and no more, so its handle can do what an ordinary program's can.
    #[test]
    fn a_program_that_may_signal_cannot_wait_for_the_signal() {
        let names = names();
        let (_app, _shown) = app(&names);
        let event = opened(&names.show_event);
        // SAFETY: the event is open; a wait of 0 ms only tests it.
        let waited = unsafe { WaitForSingleObject(event.as_raw_handle(), 0) };
        assert_eq!((waited, last_error()), (WAIT_FAILED, ERROR_ACCESS_DENIED));
    }

    #[test]
    fn a_raised_program_ends_the_app_from_any_session() {
        let names = names();
        assert_eq!(close_app(&names), Ok(false), "no app yet");
        let (app, closed) = app_that_tells(&names);
        assert!(app.can_be_closed() && names.close_event.starts_with(r"Global\"));
        assert_eq!(close_app(&names), Ok(true));
        assert_eq!(closed.recv_timeout(limit()), Ok(()));
        assert_eq!(close_app(&names), Ok(true), "the event stays while the app does");
        drop(app);
        assert_eq!(close_app(&names), Ok(false), "it goes with the app");
    }

    /// The apps of two administrators who are signed in: each has names of its own session, and both share this one.
    #[test]
    fn one_signal_ends_every_app() {
        let first = names();
        let second = AppNames { close_event: first.close_event.clone(), ..names() };
        let (_first, first_closed) = app_that_tells(&first);
        let (second_app, second_closed) = app_that_tells(&second);
        assert!(second_app.can_be_closed());
        assert_eq!(close_app(&first), Ok(true));
        assert_eq!(first_closed.recv_timeout(limit()), Ok(()));
        assert_eq!(second_closed.recv_timeout(limit()), Ok(()));
    }

    #[test]
    fn an_ordinary_program_cannot_end_the_app() {
        let names = names();
        let (_app, closed) = app_that_tells(&names);
        assert!(as_ordinary_user(|| close_app(&names)).is_err());
        assert_eq!(closed.recv_timeout(Duration::from_millis(300)), Err(RecvTimeoutError::Timeout));
    }

    /// `close_app` asks for a second right beside the one to set the event, so that one is asked for alone here.
    #[test]
    fn an_ordinary_program_may_not_open_the_event_that_ends_the_app() {
        let names = names();
        let (_app, _closed) = app_that_tells(&names);
        let name = wide(&names.close_event);
        let open = || {
            // SAFETY: the name is NUL-terminated and outlives the call.
            let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
            (event.is_null(), last_error())
        };
        assert_eq!(as_ordinary_user(open), (true, ERROR_ACCESS_DENIED));
    }

    /// TS-R12.
    #[test]
    fn a_taken_name_does_not_keep_the_app_from_starting() {
        let names = names();
        let theirs = as_ordinary_user(|| plain_event(&names.close_event));
        let (app, _closed) = app_that_tells(&names);
        assert!(!app.can_be_closed());
        assert!(close_app(&names).is_err());
        // SAFETY: the event is open; a wait of 0 ms only tests it.
        assert_eq!(unsafe { WaitForSingleObject(theirs.as_raw_handle(), 0) }, WAIT_TIMEOUT, "the event was set");
        drop((app, theirs));
        // Something that is no event.
        let _mutex = EngineMutex::take(&names.close_event).ok().expect("the name is free");
        let (app, _closed) = app_that_tells(&names);
        assert!(!app.can_be_closed() && close_app(&names).is_err());
    }

    /// Windows makes no event whose name has another backslash, and that is neither of the errors of a taken name.
    #[test]
    fn an_event_that_windows_does_not_make_does_not_keep_the_app_from_starting() {
        let names = AppNames { close_event: format!(r"Global\{}\close", test_name("no-folder")), ..names() };
        let (app, _closed) = app_that_tells(&names);
        assert!(!app.can_be_closed());
        assert!(signal_app(&names, Duration::ZERO), "all else is as usual");
    }

    #[test]
    fn only_the_users_no_is_declined() {
        let error = |code: u32| io::Error::from_raw_os_error(code as i32);
        assert!(matches!(refused(error(ERROR_CANCELLED)), Raise::Declined));
        assert!(matches!(refused(error(ERROR_ACCESS_DENIED)), Raise::Failed(_)));
    }

    /// The library `prepare_process`'s test puts in a folder of PATH.
    const PLANTED: &str = "lazymkv-planted.dll";

    /// Whether Windows finds and loads `PLANTED` by its name alone.
    fn loads_planted() -> bool {
        let name = wide(PLANTED);
        // SAFETY: the name is NUL-terminated and outlives the call; the library is a copy of one of Windows' own.
        let library = unsafe { LoadLibraryW(name.as_ptr()) };
        if library.is_null() {
            return false;
        }
        // SAFETY: LoadLibraryW just returned the library, and it is let go once.
        unsafe { FreeLibrary(library) };
        true
    }

    /// The line `prepared_child` writes at its end; the harness itself writes the test's name.
    const CHILD_DONE: &str = "the child found all as it should be";

    /// The process that the next test starts: this test binary running only this test. Without the variable it returns
    /// at once.
    #[test]
    #[ignore]
    fn prepared_child() {
        if std::env::var_os("LAZYMKV_TEST_HELPER").is_none() {
            return;
        }
        let drive_entry = || std::env::vars_os().any(|(name, _)| name == "=Z:");
        assert!(drive_entry(), "the entry of a drive did not reach this process");
        assert!(loads_planted(), "the library is not found even before");
        let windows = Some(OsString::from_wide(&windows_folder().unwrap()));
        let named = || WINDOWS_FOLDER.map(|name| std::env::var_os(name));
        let wrong = named().iter().all(|folder| folder.is_some() && *folder != windows);
        assert!(wrong, "no wrong Windows folder reached this process: {:?}", named());
        prepare_process();
        assert_eq!(named(), [windows.clone(), windows]);
        assert!(drive_entry(), "the entry of a drive was removed");
        let left = names_to_drop(std::env::vars_os().map(|(name, _)| name));
        assert_eq!(left, Vec::<OsString>::new());
        assert!(std::env::var_os("PATH").is_some());
        assert!(!loads_planted(), "a library was loaded from a folder of PATH");
        println!("{CHILD_DONE}");
    }

    /// In a process of its own, since the variables of this one belong to every test.
    #[test]
    fn prepare_process_takes_neither_variables_nor_libraries_nor_the_windows_folder_from_the_user() {
        let scratch = Scratch::new("prepare");
        let system = std::path::PathBuf::from(String::from_utf16(&windows_folder().unwrap()).unwrap()).join("System32");
        std::fs::copy(system.join("version.dll"), scratch.0.join(PLANTED)).unwrap();
        let mut path = scratch.0.clone().into_os_string();
        path.push(";");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "win::instance::tests::prepared_child", "--ignored", "--nocapture"])
            .env("LAZYMKV_TEST_HELPER", "prepare")
            .env("GPUI_DISABLE_DIRECT_COMPOSITION", "1")
            // Windows' own entry for the current folder of a drive.
            .env("=Z:", r"Z:\")
            .env("PATH", path)
            .envs(WINDOWS_FOLDER.map(|name| (name, scratch.0.join("not-there"))))
            .output()
            .unwrap();
        let (out, err) = (String::from_utf8_lossy(&child.stdout), String::from_utf8_lossy(&child.stderr));
        assert!(child.status.success() && out.contains(CHILD_DONE), "{}\n{out}\n{err}", child.status);
    }
}
