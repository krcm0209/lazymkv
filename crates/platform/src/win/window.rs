//! What the desktop app's own window needs of Windows beside GPUI, since the app draws the window's top bar itself (its
//! design, part 5.2): GPUI can make a window fill the screen but not give it its old size back, and Windows does not
//! open the window's menu by itself at a right-click on a bar that is not its own.
//!
//! Both functions are for the thread that has the window, and both only ask: what they ask for happens once that
//! thread takes its next messages. So they can be called while GPUI handles an event.

use std::ptr::{from_mut, null_mut};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{FALSE, HWND, LPARAM, TRUE};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetMessagePos, GetWindowLongW, IsWindowVisible, PostMessageW, ShowWindowAsync, GWL_STYLE,
    SW_RESTORE, WINDOW_STYLE, WS_SYSMENU,
};

/// The message that opens a window's menu at a place on the screen. Microsoft does not document it. It is what the
/// taskbar sends to a window, and `DefWindowProcW` answers it. The documented way, `TrackPopupMenuEx`, would leave it
/// to this program which entries can be chosen. Should Windows ever stop answering this message, only the right-click
/// on the bar is lost: Alt+Space opens the same menu without it.
const WM_POPUPSYSTEMMENU: u32 = 0x0313;

/// Gives this thread's window, which fills the screen, its old size back. Without such a window nothing happens.
/// Def: the desktop app's shell, task 10b. Use: the same, a screen reader's press on Restore.
pub fn restore_window() {
    if let Some(window) = shown_window() {
        // SAFETY: the call takes a window of this thread and a number. Unlike ShowWindow it sends the window nothing
        // before it returns.
        unsafe { ShowWindowAsync(window, SW_RESTORE) };
    }
}

/// Opens the menu of this thread's window, the one of Alt+Space, where the mouse was at the last message. It is meant
/// for a right-click on the bar.
/// Def: the desktop app's shell, task 10b. Use: the same.
pub fn open_window_menu() {
    if let Some(window) = shown_window() {
        // SAFETY: the window is this thread's, and the message carries a place on the screen and no pointer. Both
        // calls give and take that place as two numbers of 16 bits in one.
        unsafe { PostMessageW(window, WM_POPUPSYSTEMMENU, 0, GetMessagePos() as LPARAM) };
    }
}

/// This thread's window that is shown and has a menu of its own, None when there is none. The app has at most one.
/// Its message boxes are on threads of their own, and the windows that GPUI and Windows keep beside it are hidden.
pub(super) fn shown_window() -> Option<HWND> {
    let mut found: HWND = null_mut();
    // SAFETY: `take` is called before this call returns, on this thread, with the address of `found`, which nothing
    // else uses meanwhile.
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(take), from_mut(&mut found) as LPARAM) };
    (!found.is_null()).then_some(found)
}

/// Puts `window` into the place that `found` is the address of, and ends the search, when it is the one that
/// `shown_window` looks for.
unsafe extern "system" fn take(window: HWND, found: LPARAM) -> BOOL {
    // SAFETY: both calls read a window of this thread and take no pointer.
    let (shown, style) = unsafe { (IsWindowVisible(window) != 0, GetWindowLongW(window, GWL_STYLE) as WINDOW_STYLE) };
    if !shown || style & WS_SYSMENU == 0 {
        return TRUE;
    }
    // SAFETY: `shown_window` gives the address of its own HWND, which lives until EnumThreadWindows returns.
    unsafe { *(found as *mut HWND) = window };
    FALSE
}

#[cfg(test)]
mod tests {
    use std::ptr::null;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, ShowWindow, SW_SHOWNOACTIVATE, WS_OVERLAPPEDWINDOW, WS_POPUP,
    };

    use super::super::wide;
    use super::*;

    /// A small window of this thread, not shown.
    fn window(style: WINDOW_STYLE) -> HWND {
        let class = wide("STATIC");
        // SAFETY: the class is one of Windows' own, and its name is NUL-terminated and outlives the call. The nulls say
        // that the window has no title, owner, menu, module or parameter.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                style,
                0,
                0,
                200,
                100,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!window.is_null(), "{}", std::io::Error::last_os_error());
        window
    }

    /// Every test has a thread of its own, so it finds only the windows that it makes.
    #[test]
    fn the_window_that_is_found_is_shown_and_has_a_menu() {
        assert_eq!(shown_window(), None);
        let [hidden, without_menu, app] = [WS_OVERLAPPEDWINDOW, WS_POPUP, WS_OVERLAPPEDWINDOW].map(window);
        assert_eq!(shown_window(), None);
        for shown in [without_menu, app] {
            // SAFETY: the window is this thread's. It is shown without coming to the front, where other tests look.
            unsafe { ShowWindow(shown, SW_SHOWNOACTIVATE) };
        }
        let found = shown_window();
        for window in [hidden, without_menu, app] {
            // SAFETY: the window was made on this thread and is destroyed once, here.
            unsafe { DestroyWindow(window) };
        }
        assert_eq!(found, Some(app));
        assert_eq!(shown_window(), None);
    }
}
