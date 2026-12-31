//! The Windows implementations of lazymkv-platform's traits and helpers (design parts 4.2, 4.3). Every `windows-sys`
//! call of the workspace sits in this module, and each `unsafe` block carries a `// SAFETY:` line saying why the call
//! is sound. The rules these implementations apply (descriptor strings, the token verdict, the share and volume rules,
//! the drive diff, the local-time text, the eject report) sit in modules that compile and are tested on every system.
//! Compiled only on Windows.

use std::ffi::{c_void, OsStr};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::Arc;
use std::thread::JoinHandle;

use windows_sys::core::HRESULT;
use windows_sys::Win32::Foundation::{GetLastError, LocalFree, ERROR_NOT_FOUND, ERROR_SUCCESS, WAIT_OBJECT_0};
use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows_sys::Win32::System::Diagnostics::Debug::{GetErrorMode, SetErrorMode, SEM_FAILCRITICALERRORS};
use windows_sys::Win32::System::ErrorReporting::{WerGetFlags, WerSetFlags, WER_FAULT_REPORTING_NO_UI};
use windows_sys::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_LOCAL_MACHINE, REG_ROUTINE_FLAGS, RRF_NOEXPAND, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

use container::hresult_error;
use pipe::{manual_event, wait_any};

mod app;
mod awake;
mod client;
mod clock;
mod console;
mod container;
mod creds;
mod dialogs;
mod drives;
mod eject;
mod files;
mod folder;
mod hand_over;
mod host;
mod instance;
mod job;
mod links;
mod look;
mod makemkv_window;
mod mutex;
mod network_drives;
mod open_up;
mod pipe;
#[cfg(any(test, feature = "fakes"))]
pub mod resist;
mod setup;
mod shares;
mod task_service;
mod tasks;
mod token;
mod top_bar;
mod tray;
mod user_start;
mod videos;
mod window;

pub use app::DesktopApp;
pub use awake::WinKeepAwake;
pub use client::{why_no_engine, PipeConnector};
pub use clock::{clock_time, short_date};
pub use console::{hide_console_window, on_console_stop, open_in_console, set_input_echo};
pub(crate) use container::{add_folder_entry, container_sid, folder_entry_present};
pub use creds::CredentialStore;
pub use dialogs::{ask, tell};
pub use drives::WinDrives;
pub use eject::WinEjector;
pub(crate) use files::{mark_sparse, move_no_replace, move_replacing};
pub use folder::{
    hold_app_folder, hold_data_folder, look_at_app_folder, look_at_data_folder, program_data, protect_app_folder,
    protect_data_folder, set_windows_folder_variables,
};
#[cfg(any(test, feature = "fakes"))]
pub(crate) use folder::hold;
pub(crate) use folder::profile_folder;
pub use hand_over::{hand_over, take_over, NotHandedOver, LONGEST};
pub use host::WinHost;
pub use instance::{
    close_app, keep_libraries_to_known_folders, prepare_process, raise_self, signal_app, AppInstance, InstanceRefusal,
    Raise,
};
pub use job::JobProcessGuard;
pub use links::open_link;
pub use look::{system_look, TextSizeWatch};
pub use makemkv_window::open_makemkv;
pub use mutex::{EngineMutex, MutexRefusal};
pub use network_drives::network_drive;
pub(crate) use open_up::open_up_folders;
pub use pipe::PipeServer;
pub use setup::ThisPc;
pub use shares::share_connector;
pub use tasks::SchTasks;
pub use token::own_token;
pub use top_bar::complete_top_bar;
pub use tray::WinTray;
pub use user_start::DesktopStarter;
pub use videos::start_explorer;
pub use window::{open_window_menu, restore_window};
pub(crate) use token::{elevation_type, linked_token, own_session, sid_string, token_of_process, Descriptor};
#[cfg(test)]
pub(crate) use host::{owned, set_medium_integrity};
#[cfg(test)]
pub(crate) use token::{read_descriptor, read_handle, read_path, ReadBack};

/// winnt.h's `MAXIMUM_ALLOWED`: an access check returns every right granted (design part 3.6). Def: T3-7. Use: T3-7.
pub(crate) const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
/// winnt.h's `SE_GROUP_INTEGRITY`, marking a token's integrity level (design part 3.6). Def: T3-7. Use: T3-7, T3-11.
pub(crate) const SE_GROUP_INTEGRITY: u32 = 0x20;

/// Turns Windows' critical-error box off for the whole process (design part 5.4; review round 1 of pull request 3,
/// V6): with `SEM_FAILCRITICALERRORS` set, a disc removed or swapped mid-read gives the reading thread an error instead
/// of a "No Disk" box that holds it until someone answers. The mode's other flags are kept, every thread of the
/// process reads it, and every child started afterwards inherits it. Def: PR #14 review round 1 (V6). Use: T3-23.
pub fn fail_critical_errors() {
    // SAFETY: both calls take and return flags only.
    unsafe { SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS) };
}

/// `HRESULT_FROM_WIN32(ERROR_NOT_FOUND)`, 0x80070490: what `WerGetFlags` answers in a process that never set its
/// flags (seen on Windows). Def: the installer's watcher, task 2. Use: `hide_crash_window`.
const NO_WER_FLAGS: HRESULT = (0x8007_0000 | ERROR_NOT_FOUND) as HRESULT;

/// Turns off, for this process, the window in which Windows Error Reporting tells of a crash. Such a window can hold
/// the dead process until someone answers it, and the watcher starts a new engine only once the old one has really
/// ended (ruling T2-3). The process's other flags are kept. It is not `SEM_NOGPFAULTERRORBOX`: with that flag Windows
/// does not call Windows Error Reporting at all, so its record of the crash would be lost, every child inherits the
/// flag, and it does not cover Rust's abort (`win::job`'s tests). In a process that never set such flags, Windows
/// answers the question for them with `NO_WER_FLAGS`, which counts as no flags. Err is that of the call that failed.
/// Def: the installer's watcher, task 2. Use: `native::run`.
pub fn hide_crash_window() -> io::Result<()> {
    let mut flags = 0;
    // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle that needs no closing, and `flags` is this
    // function's own and outlives the call.
    let read = unsafe { WerGetFlags(GetCurrentProcess(), &mut flags) };
    if read == NO_WER_FLAGS {
        flags = 0;
    } else if read < 0 {
        return Err(hresult_error(read));
    }
    // SAFETY: the call takes flags only.
    let set = unsafe { WerSetFlags(flags | WER_FAULT_REPORTING_NO_UI) };
    if set < 0 {
        return Err(hresult_error(set));
    }
    Ok(())
}

/// Lets every other program bring a window to the front, until the user's next input. Windows takes this only from a
/// program that may do so itself, such as the one that has the front or one that it started. So this is called right
/// before another program is to show a window that the user asked for here. A refusal is no error: the other program's
/// button in the taskbar then blinks.
/// Def: the desktop app's shell, task 10. Use: `signal_app`, `open_lowered`, and the start that hands over to the task.
pub fn pass_front_on() {
    // SAFETY: the call takes a number, here the one that stands for every process.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// How often what is on the clipboard has changed, as Windows counts it: another number means that something was
/// written there since, by whatever program. It does not open the clipboard, so it never waits for a program that has
/// it open. Always 0 where this process may not use the clipboard.
/// Def: the review page of a movie, task 15. Use: the desktop app's "Copy".
pub fn clipboard_changes() -> u32 {
    // SAFETY: the call takes nothing and returns a number.
    unsafe { GetClipboardSequenceNumber() }
}

/// `text` as UTF-16 code units with a terminating NUL, for the wide-string arguments of Win32 calls (design part
/// 4.3). Def: T3-2. Use: T3-2 to T3-4, T3-7, T3-11 to T3-16.
pub(crate) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// `units` up to its first NUL, or all of it when it holds none (design part 4.3). Def: T3-7. Use: T3-7, PR #14
/// review (F1, F2).
pub(crate) fn until_nul(units: &[u16]) -> &[u16] {
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    &units[..end]
}

/// The calling thread's last error code. Def: PR #14 review round 1 (R45). Use: the pipe, client, mutex, eject, drives
/// and shares modules (T3-2, T3-11, T3-12, T3-14 to T3-16).
pub(crate) fn last_error() -> u32 {
    // SAFETY: GetLastError takes nothing and reads the calling thread's last error; every caller calls it first after
    // the call whose error it reads, including CreateMutexW's ERROR_ALREADY_EXISTS on success.
    unsafe { GetLastError() }
}

/// Memory a Windows call allocated with LocalAlloc, freed with `LocalFree` on drop. Def: T3-7, moved here by PR #14
/// review round 1 (R47). Use: T3-2, T3-3, T3-7.
pub(crate) struct LocalMemory(pub(crate) *mut c_void);

impl Drop for LocalMemory {
    fn drop(&mut self) {
        // SAFETY: every `LocalMemory` holds a non-null pointer that a call allocated with LocalAlloc; it is freed once,
        // here.
        unsafe { LocalFree(self.0) };
    }
}

/// A thread that waits for events until this value drops, which ends the thread and joins it. So the value must not be
/// dropped on that thread. Def: the desktop app's shell, task 4. Use: `AppInstance`, `TextSizeWatch`.
pub(crate) struct Listener {
    /// The event that asks the thread to end.
    stop: Arc<OwnedHandle>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    /// Starts `run` on a thread called `name`. `run` gets the event that asks it to end, and waits for its own events
    /// with `came`, which knows both.
    pub(crate) fn start(name: &str, run: impl FnOnce(&OwnedHandle) + Send + 'static) -> io::Result<Listener> {
        let stop = Arc::new(manual_event()?);
        let seen = Arc::clone(&stop);
        let thread = std::thread::Builder::new().name(name.into()).spawn(move || run(&seen))?;
        Ok(Listener { stop, thread: Some(thread) })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: `stop` is this value's own open event.
        unsafe { SetEvent(self.stop.as_raw_handle()) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Waits for `event` on a `Listener`'s thread: true once it is set; false once `stop` is, also when both are, and when
/// Windows refuses the wait, so that the thread ends then instead of running in circles.
/// Def: the desktop app's shell, task 4. Use: `AppInstance`, `TextSizeWatch`.
pub(crate) fn came(stop: &OwnedHandle, event: &OwnedHandle) -> bool {
    wait_any(&[stop.as_raw_handle(), event.as_raw_handle()]) == WAIT_OBJECT_0 + 1
}

/// The string value `value` of the key `key` below the predefined root `root`, as UTF-16 units up to its first NUL,
/// read with `RegGetValueW` under `flags`: the `RRF_RT_*` types it may have, with `RRF_NOEXPAND` where a
/// `REG_EXPAND_SZ` value must come back unexpanded. None when it is absent, of another type, or cannot be read. The
/// call opens and closes the key itself, so no key handle is left open on any path (design parts 3.5, 3.6, 7.2;
/// whole-branch review F1, F2). Def: PR #14 review (F1). Use: T3-7 (`app_key`), PR #14 review (F1, F2).
pub(crate) fn registry_text(root: HKEY, key: &str, value: &str, flags: REG_ROUTINE_FLAGS) -> Option<Vec<u16>> {
    let (key, value) = (wide(key), wide(value));
    let mut size = 0u32;
    // SAFETY: both names are NUL-terminated and outlive the call; with no type or data pointer, the call writes only
    // the value's size in bytes to `size`.
    let status = unsafe { RegGetValueW(root, key.as_ptr(), value.as_ptr(), flags, null_mut(), null_mut(), &mut size) };
    if status != ERROR_SUCCESS {
        return None;
    }
    let mut data = vec![0u16; (size as usize).div_ceil(2).max(1)];
    let mut written = u32::try_from(data.len() * 2).ok()?;
    // SAFETY: as above; `data` holds `written` bytes, the size passed, and the call writes at most that many to it and
    // the count it wrote to `written`.
    let status = unsafe {
        RegGetValueW(root, key.as_ptr(), value.as_ptr(), flags, null_mut(), data.as_mut_ptr().cast(), &mut written)
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    // The count in a binding whose address is never taken, checked non-zero and bounded by the buffer before it bounds
    // the read.
    let units = written as usize / 2;
    if units == 0 {
        return None;
    }
    Some(until_nul(&data[..units.min(data.len())]).to_vec())
}

/// `crate::machine_registry_text`: the `REG_SZ` value in the 64-bit view, never expanded from the environment.
pub(crate) fn machine_registry_text(key: &str, value: &str) -> Option<String> {
    let flags = RRF_RT_REG_SZ | RRF_NOEXPAND | RRF_SUBKEY_WOW6464KEY;
    String::from_utf16(&registry_text(HKEY_LOCAL_MACHINE, key, value, flags)?).ok()
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::ErrorReporting::WER_FAULT_REPORTING_FLAG_NOHEAP;

    use super::*;

    /// The test first takes the flag off, since a process inherits its parent's mode and the SSH session's already
    /// holds it, so the call under test is what sets it.
    #[test]
    fn fail_critical_errors_adds_only_its_flag() {
        // SAFETY: GetErrorMode takes no argument and returns the process's flags.
        let inherited = unsafe { GetErrorMode() };
        println!("inherited error mode: {inherited:#x}");
        // SAFETY: SetErrorMode takes and returns flags only.
        unsafe { SetErrorMode(inherited & !SEM_FAILCRITICALERRORS) };
        // SAFETY: as GetErrorMode above.
        let before = unsafe { GetErrorMode() };
        assert_eq!(before & SEM_FAILCRITICALERRORS, 0, "the flag could not be taken off");
        fail_critical_errors();
        // SAFETY: as above.
        let after = unsafe { GetErrorMode() };
        assert_eq!(after, before | SEM_FAILCRITICALERRORS, "the mode before was {before:#x}");
        fail_critical_errors();
        // SAFETY: as above.
        assert_eq!(unsafe { GetErrorMode() }, after, "a second call changed the mode");
    }

    /// The test starts as a process that never set its flags, which it is while no other test of this crate sets
    /// them. It then takes the flag off and sets another, so that there is one to keep.
    #[test]
    fn hide_crash_window_adds_only_its_flag() {
        fn flags() -> u32 {
            let mut flags = 0;
            // SAFETY: GetCurrentProcess takes nothing and returns a pseudo handle, and `flags` outlives the call.
            let read = unsafe { WerGetFlags(GetCurrentProcess(), &mut flags) };
            if read == NO_WER_FLAGS {
                return 0;
            }
            assert_eq!(read, 0, "WerGetFlags failed with {read:#x}");
            flags
        }
        assert_eq!(flags(), 0, "flags were set before the test");
        hide_crash_window().unwrap();
        assert_eq!(flags(), WER_FAULT_REPORTING_NO_UI);
        let other = (flags() & !WER_FAULT_REPORTING_NO_UI) | WER_FAULT_REPORTING_FLAG_NOHEAP;
        // SAFETY: WerSetFlags takes flags only.
        let set = unsafe { WerSetFlags(other) };
        assert_eq!(set, 0, "WerSetFlags failed with {set:#x}");
        let before = flags();
        assert_eq!(before, other, "the flags of the test could not be set");
        hide_crash_window().unwrap();
        let after = flags();
        assert_eq!(after, before | WER_FAULT_REPORTING_NO_UI, "the flags before were {before:#x}");
        hide_crash_window().unwrap();
        assert_eq!(flags(), after, "a second call changed the flags");
    }

    #[test]
    fn a_text_value_of_the_machine_is_read() {
        let key = r"SOFTWARE\Microsoft\Windows\CurrentVersion";
        let folder = machine_registry_text(key, "ProgramFilesDir").expect("every Windows names it");
        assert!(std::path::Path::new(&folder).is_absolute(), "{folder}");
        assert_eq!(machine_registry_text(key, "lazymkv-no-such-value"), None);
        // `DevicePath` is a `REG_EXPAND_SZ` value: not text of the machine as it stands.
        assert_eq!(machine_registry_text(key, "DevicePath"), None);
    }
}
