//! The console's stop events (design part 3.8; Ruling W19, amended at review round 1 of pull request 3, V4 and V8):
//! Ctrl+C and Ctrl+Break, which Windows gives no time limit, and the console window's close, after which Windows ends
//! the process 5 s later (SPI_GETHUNGAPPTIMEOUT) whatever the routine does. They reach the one handler the engine
//! installs, through a routine registered once with `SetConsoleCtrlHandler`. Windows runs the routine on a thread it
//! creates for each event. A forced shutdown that cancelled a tool step, whose S56 pause is 10 s, is cut off there,
//! and the next start resumes what it left.
//!
//! A logoff, restart or shutdown never reaches the routine. A process that loads user32, as the engine does for the
//! drive watcher's window, is a windowed application to Windows, which sends WM_QUERYENDSESSION and WM_ENDSESSION to
//! that window. The window leaves them to Windows' default, so the engine ends without the request (design part 3.8;
//! W19 amended at review round 1 of pull request 3, V4 and V8).
//!
//! It also hides the process's console window, which `lazymkv-engine --no-window` does first so that no window on the
//! desktop can be closed to stop it (OR-10), and turns the console's echo of typed input off and on, which
//! `lazymkvctl share-login` does around the password (OR-3).
//!
//! And it opens a console window with lazymkvctl in it, for the desktop app (SP-R22).

use std::io;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use windows_sys::core::BOOL;
use windows_sys::Win32::System::Console::{SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT};
use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;

use super::tasks::system_folder;
use crate::console::console_line;

/// The handler `routine` calls; None until `on_console_stop` sets one.
static HANDLER: Mutex<Option<Box<dyn Fn() + Send + Sync>>> = Mutex::new(None);
/// Whether `routine` is registered with Windows; `on_console_stop` registers it the first time only.
static REGISTERED: AtomicBool = AtomicBool::new(false);
/// How long the routine sleeps at a time while it waits for the process to end.
const EXIT_WAIT: Duration = Duration::from_millis(100);

/// What the routine does once the handler ran (design part 3.8; Ruling W19).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StopKind {
    /// Ctrl+C or Ctrl+Break: the routine returns at once, and the engine stops on its own.
    Return,
    /// The console window's close (its close button, closing its Windows Terminal tab, or Task Manager's End task on
    /// it); Windows ends the process 5 s later, and at once when the routine returns, so the routine waits for the
    /// process to end instead.
    WaitForExit,
}

/// The kind of the console event `code`; None for a code that is not a stop event, a logoff's or a shutdown's among
/// them, which the routine declines, so Windows' default handler ends the process (design part 3.8; review round 1
/// of pull request 3, V4).
fn stop_kind(code: u32) -> Option<StopKind> {
    match code {
        CTRL_C_EVENT | CTRL_BREAK_EVENT => Some(StopKind::Return),
        CTRL_CLOSE_EVENT => Some(StopKind::WaitForExit),
        _ => None,
    }
}

/// The handler's lock, taken through a poisoned state, so the routine never panics on it.
fn lock() -> MutexGuard<'static, Option<Box<dyn Fn() + Send + Sync>>> {
    HANDLER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Replaces the handler `routine` calls; None removes it.
fn set_handler(handler: Option<Box<dyn Fn() + Send + Sync>>) {
    *lock() = handler;
}

/// The routine registered with `SetConsoleCtrlHandler`. For a stop event with a handler set, it calls the handler under
/// the lock and releases the lock; then, for `WaitForExit`, it sleeps until Windows or the engine's own exit ends the
/// process, and for `Return` it returns TRUE (1). Another code, or no handler, returns FALSE (0), so the next routine,
/// in the end the default one, handles the event.
extern "system" fn routine(code: u32) -> BOOL {
    let Some(kind) = stop_kind(code) else {
        return 0;
    };
    {
        let handler = lock();
        let Some(handler) = handler.as_ref() else {
            return 0;
        };
        handler();
    }
    if kind == StopKind::WaitForExit {
        loop {
            thread::sleep(EXIT_WAIT);
        }
    }
    1
}

/// Calls `handler` on the console's stop events through `SetConsoleCtrlHandler` (design part 3.8; Ruling W19, amended
/// at review round 1 of pull request 3, V4 and V8): Ctrl+C and Ctrl+Break, after which the handler routine returns at
/// once, and the console window's close, after which it waits for the process to end, since Windows ends the process
/// when the routine returns and 5 s after the close in any case. A logoff, restart or shutdown never reaches the
/// routine in the engine, whose drive watcher's window makes it a windowed application to Windows (the module's doc).
/// A second call replaces the handler. Err is `SetConsoleCtrlHandler`'s. Def: T3-23. Use: T3-23.
pub fn on_console_stop(handler: Box<dyn Fn() + Send + Sync>) -> io::Result<()> {
    set_handler(Some(handler));
    if REGISTERED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let registered: unsafe extern "system" fn(u32) -> BOOL = routine;
    // SAFETY: `registered` is `routine`, a function of this module with the signature `PHANDLER_ROUTINE` names, so it
    // lives as long as the process; it touches only the static `HANDLER`, and a panic inside it aborts the process
    // instead of unwinding into Windows, since its ABI is `system`, not `system-unwind`.
    if unsafe { SetConsoleCtrlHandler(Some(registered), 1) } == 0 {
        let error = io::Error::last_os_error();
        REGISTERED.store(false, Ordering::SeqCst);
        return Err(error);
    }
    Ok(())
}

/// Hides this process's console window with `ShowWindow(GetConsoleWindow(), SW_HIDE)` (OR-10; the trial of
/// 2026-12-14 found that the task's console is a classic console window, which this hides, and that detaching from
/// the console leaves the window open). True when the process has a console window of its own and it was hidden;
/// false when it has none, or shares its console with another process, such as a Command Prompt, whose window stays
/// shown (whole-branch review M1). The console stays attached, so standard error still goes to it, unseen.
/// Def: OR-10. Use: OR-10.
pub fn hide_console_window() -> bool {
    use windows_sys::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    // SAFETY: GetConsoleWindow takes no argument and returns null when the process has no console window.
    let window = unsafe { GetConsoleWindow() };
    if window.is_null() {
        return false;
    }
    // Whole-branch review M1: a console another process shares, such as the Command Prompt the engine is typed in, is
    // not the engine's to hide. The count is of every process on the console, however many fit in `processes`.
    let mut processes = [0u32; 2];
    // SAFETY: `processes` holds as many entries as the length passed.
    if unsafe { GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) } != 1 {
        return false;
    }
    // SAFETY: `window` is this process's console window; ShowWindow's answer is the window's previous visibility, not
    // an error, so it is not read.
    unsafe { ShowWindow(window, SW_HIDE) };
    true
}

/// Turns the echo of typed input on standard input's console on (`on`) or off, keeping every other mode bit
/// (OR-3: `share-login`'s password is not shown). Ok and no change when standard input is not a console, that is when
/// `GetConsoleMode` fails on it; Err is `SetConsoleMode`'s. Def: OR-3. Use: OR-3.
pub fn set_input_echo(on: bool) -> io::Result<()> {
    use windows_sys::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, ENABLE_ECHO_INPUT, STD_INPUT_HANDLE,
    };
    // SAFETY: GetStdHandle takes no pointer.
    let input = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    let mut mode = 0;
    // SAFETY: `mode` is a u32 GetConsoleMode writes; it fails, writing nothing, when `input` is not a console.
    if unsafe { GetConsoleMode(input, &mut mode) } == 0 {
        return Ok(());
    }
    let mode = if on { mode | ENABLE_ECHO_INPUT } else { mode & !ENABLE_ECHO_INPUT };
    // SAFETY: `input` is a console input handle, as GetConsoleMode just found.
    if unsafe { SetConsoleMode(input, mode) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Starts `lazymkvctl.exe` of `folder` with `words` in a console window of its own that waits for a key at its end
/// (SP-R22), and does not wait for it. `cmd.exe` is the one of Windows' system folder, and runs no AutoRun command
/// (`/d`). A word that `console_line` refuses is `InvalidInput`, and nothing is started then.
/// Def: the desktop app's status page, task 1.
pub fn open_in_console(folder: &Path, words: &[&str]) -> io::Result<()> {
    let line = console_line(words)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "a word is not plain letters, digits and -"))?;
    let cmd = system_folder().map_err(io::Error::other)?.join("cmd.exe");
    // Not `arg`, whose quoting is not the one `cmd.exe` reads. It takes away the outer quotes and runs the rest.
    Command::new(cmd)
        .raw_arg(format!("/d /c \"{line}\""))
        .creation_flags(CREATE_NEW_CONSOLE)
        .current_dir(folder)
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT, CTRL_C_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
    };

    #[test]
    fn a_refused_word_opens_no_window() {
        let error = open_in_console(Path::new(r"C:\"), &["review", "a&b"]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    /// Review round 1 of pull request 3 (V4): a logoff and a shutdown (5 and 6) are declined like codes 3 and 4, so
    /// Windows' default handler ends the process (design part 3.8).
    #[test]
    fn ctrl_c_and_ctrl_break_return_at_once_close_waits_and_logoff_and_shutdown_are_declined() {
        assert_eq!(stop_kind(CTRL_C_EVENT), Some(StopKind::Return));
        assert_eq!(stop_kind(CTRL_BREAK_EVENT), Some(StopKind::Return));
        assert_eq!(stop_kind(CTRL_CLOSE_EVENT), Some(StopKind::WaitForExit));
        assert_eq!((CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT), (5, 6));
        for code in [CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT, 3, 4] {
            assert_eq!(stop_kind(code), None, "{code}");
        }
    }

    #[test]
    fn the_routine_calls_the_handler_for_ctrl_c_and_declines_another_code() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        set_handler(Some(Box::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        })));
        let (ctrl_c, other) = (routine(CTRL_C_EVENT), routine(3));
        set_handler(None);
        assert_eq!((ctrl_c, other, calls.load(Ordering::SeqCst)), (1, 0, 1));
        assert_eq!(routine(CTRL_C_EVENT), 0, "with no handler the routine declines");
    }

    /// The arguments that make this test binary run only `probe_child`.
    const PROBE_ARGS: [&str; 4] = ["--exact", "win::console::tests::probe_child", "--ignored", "--nocapture"];

    /// This test binary as `probe_child` in `mode`, created with `flags`: its standard output, after asserting that it
    /// succeeded.
    fn probe(mode: &str, flags: u32) -> String {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(PROBE_ARGS)
            .env("LAZYMKV_TEST_HELPER", mode)
            .creation_flags(flags)
            .output()
            .unwrap();
        assert!(output.status.success(), "the probe failed: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// The line of `output` that starts with `prefix`.
    fn line<'a>(output: &'a str, prefix: &str) -> &'a str {
        output.lines().find(|line| line.starts_with(prefix)).unwrap_or_else(|| panic!("no {prefix} line in {output}"))
    }

    /// A handle to `name` (`CONIN$` or `NUL`) opened for reading and writing, set as standard input.
    fn set_stdin(name: &str) {
        use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
        use windows_sys::Win32::System::Console::{SetStdHandle, STD_INPUT_HANDLE};
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: `wide` is NUL-terminated and outlives the call; the other pointers are null.
        let handle = unsafe {
            CreateFileW(wide.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(),
                OPEN_EXISTING, 0, std::ptr::null_mut())
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE, "{name}: {}", io::Error::last_os_error());
        // SAFETY: SetStdHandle takes the handle by value; the handle stays open for the probe's life.
        assert_ne!(unsafe { SetStdHandle(STD_INPUT_HANDLE, handle) }, 0, "{}", io::Error::last_os_error());
    }

    /// Whether standard input's console mode has ENABLE_ECHO_INPUT.
    fn echo_is_on() -> bool {
        use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, ENABLE_ECHO_INPUT, STD_INPUT_HANDLE};
        let mut mode = 0;
        // SAFETY: GetStdHandle takes no pointer; `mode` is a u32 GetConsoleMode writes.
        assert_ne!(unsafe { GetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), &mut mode) }, 0, "{}", io::Error::last_os_error());
        mode & ENABLE_ECHO_INPUT != 0
    }

    /// Whether this process's console window is visible.
    fn window_visible() -> bool {
        use windows_sys::Win32::System::Console::GetConsoleWindow;
        use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        // SAFETY: neither call takes a pointer; IsWindowVisible is false for a null window.
        unsafe { IsWindowVisible(GetConsoleWindow()) != 0 }
    }

    /// The child `probe` starts, in the mode LAZYMKV_TEST_HELPER names. `hide-probe` prints whether the console window
    /// was visible, then `hide_console_window`'s answer and whether it is visible after; `echo-probe` sets standard
    /// input to the console, prints the echo bit after `set_input_echo(false)` and after `set_input_echo(true)`, then
    /// sets standard input to NUL and prints whether `set_input_echo(false)` is Ok; `shared-hide-probe` starts a second
    /// probe on its own console, `shared-hide-inner`, which prints `hide_console_window`'s answer and whether the window
    /// is visible after, then prints whether it is visible to the first. Any other mode returns at once.
    #[test]
    #[ignore]
    fn probe_child() {
        match std::env::var("LAZYMKV_TEST_HELPER").as_deref() {
            Ok("hide-probe") => {
                let before = window_visible();
                let hidden = hide_console_window();
                println!("before={before} hidden={hidden} after={}", window_visible());
            }
            Ok("shared-hide-probe") => {
                // A second process on this console, as a Command Prompt is when the engine is typed in it.
                let inner = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(PROBE_ARGS)
                    .env("LAZYMKV_TEST_HELPER", "shared-hide-inner")
                    .output()
                    .unwrap();
                print!("{}", String::from_utf8_lossy(&inner.stdout));
                println!("outer after={}", window_visible());
            }
            Ok("shared-hide-inner") => {
                println!("shared hidden={} after={}", hide_console_window(), window_visible());
            }
            Ok("echo-probe") => {
                set_stdin("CONIN$");
                set_input_echo(false).unwrap();
                let off = echo_is_on();
                set_input_echo(true).unwrap();
                println!("echo={off} echo={}", echo_is_on());
                set_stdin("NUL");
                println!("nul={}", set_input_echo(false).is_ok());
            }
            _ => {}
        }
    }

    /// OR-10: a console window of its own, as the task gives the engine, is hidden.
    #[test]
    fn a_new_console_window_is_hidden() {
        use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;
        let output = probe("hide-probe", CREATE_NEW_CONSOLE);
        assert_eq!(line(&output, "before="), "before=true hidden=true after=false", "{output}");
    }

    /// Whole-branch review M1: a console window that another process shares, as the Command Prompt the engine is typed
    /// in, is left shown, so `--no-window` typed at a prompt never hides the prompt's own window.
    #[test]
    fn a_console_shared_with_another_process_is_left_alone() {
        use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;
        let output = probe("shared-hide-probe", CREATE_NEW_CONSOLE);
        assert_eq!(line(&output, "shared "), "shared hidden=false after=true", "{output}");
        assert_eq!(line(&output, "outer "), "outer after=true", "{output}");
    }

    /// OR-10: a process with no console has no window to hide.
    #[test]
    fn a_process_with_no_console_hides_nothing() {
        use windows_sys::Win32::System::Threading::DETACHED_PROCESS;
        let output = probe("hide-probe", DETACHED_PROCESS);
        assert_eq!(line(&output, "before="), "before=false hidden=false after=false", "{output}");
    }

    /// OR-3: the echo goes off and on at a console, and standard input that is not a console is left alone.
    #[test]
    fn echo_is_turned_off_and_on_at_a_console_and_left_alone_elsewhere() {
        use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;
        let output = probe("echo-probe", CREATE_NEW_CONSOLE);
        assert_eq!(line(&output, "echo="), "echo=false echo=true", "{output}");
        assert_eq!(line(&output, "nul="), "nul=true", "{output}");
    }
}
