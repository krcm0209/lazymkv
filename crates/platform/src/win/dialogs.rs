//! Windows' own message boxes, for what the desktop app says before it has a window and for the question before it
//! closes (its design, part 7). The sentences come from the caller.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, MessageBoxW, IDYES, MB_DEFBUTTON2, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, WS_EX_TOPMOST, WS_POPUP,
};

use super::wide;

/// Shows `text` under `title` in front of the other windows, and returns once the user has closed it, or at once when
/// Windows cannot show it. It blocks: call it on a thread of its own, never on the window's.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub fn tell(title: &str, text: &str) {
    message_box(title, text, MB_OK);
}

/// Asks `text` under `title` with Yes and No, where No is the button that Enter presses. True only for Yes: also false
/// when Windows cannot show the question. It blocks: call it on a thread of its own, never on the window's.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub fn ask(title: &str, text: &str) -> bool {
    message_box(title, text, MB_YESNO | MB_DEFBUTTON2) == IDYES
}

/// Shows a message box with the buttons of `style` and returns the button pressed, 0 when it is not shown. Windows does
/// not let a program that Task Scheduler started take the front, so MB_SETFOREGROUND alone could leave the box behind
/// other windows. MB_TOPMOST is to keep it above them and did not always do so in CI, so the box also belongs to an
/// `Owner`, since Windows keeps a window above the one it belongs to (Ruling SH-E25).
fn message_box(title: &str, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let (title, text) = (wide(title), wide(text));
    let owner = Owner::new();
    // SAFETY: both texts are NUL-terminated and outlive the call, which only reads them; the owner is this thread's own
    // window, or null, which says that the box belongs to no window.
    unsafe { MessageBoxW(owner.0, text.as_ptr(), title.as_ptr(), style | MB_SETFOREGROUND | MB_TOPMOST) }
}

/// The window a message box belongs to: above the windows that are not topmost, without a title, and never shown. It is
/// made and destroyed on the box's own thread, as Windows asks. Null when Windows makes none; the box is shown all the
/// same then.
struct Owner(HWND);

impl Owner {
    fn new() -> Owner {
        let class = wide("STATIC");
        // SAFETY: the class is one of Windows' own, and its name is NUL-terminated and outlives the call. The nulls say
        // that the window has no title, owner, menu, module or parameter.
        Owner(unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        })
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the window came from this value's CreateWindowExW on this same thread, since the value never
            // leaves `message_box`, and is destroyed once, here.
            unsafe { DestroyWindow(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetDlgItem, GetForegroundWindow, GetWindow, GetWindowLongW, IsWindow, IsWindowVisible,
        PostMessageW, SendMessageW, DC_HASDEFID, DM_GETDEFID, GWL_EXSTYLE, GW_OWNER, IDCANCEL, IDNO, IDOK,
        WINDOW_EX_STYLE, WM_CLOSE, WM_COMMAND,
    };

    use super::*;
    use crate::security::test_name;
    use crate::testutil::{ci_factor, skip};

    /// What became of a box.
    enum Shown<T> {
        /// A box came up and was closed: the id that it named as its default button's, and the answer.
        Pressed(MESSAGEBOX_RESULT, T),
        /// Windows showed none and the call returned with this answer.
        Refused(T),
        /// None was found, and the call still waits.
        Hidden,
    }

    /// The extended style of `window`; WS_EX_TOPMOST in it says that the window stays above the others.
    fn extended_style(window: HWND) -> WINDOW_EX_STYLE {
        // SAFETY: the call reads one number of a window and takes no pointer; a window that is gone gives 0.
        unsafe { GetWindowLongW(window, GWL_EXSTYLE) as WINDOW_EX_STYLE }
    }

    /// Shows a box with `show` and closes it: with its button `button`, or for None as the X in its corner does it
    /// (Ruling SH-E24). The id that DM_GETDEFID gives will not do for that: in CI it was 1 for a box with only OK, and
    /// the box stayed open on it. Its one button probably has the id 2, IDCANCEL. When no box appears, a line says so.
    ///
    /// A box that comes up must be above the other windows, and must belong to a window that nobody sees and that is
    /// gone once the box is closed (Ruling SH-E25).
    fn press<T: Send + 'static>(
        button: Option<MESSAGEBOX_RESULT>,
        show: impl FnOnce(&str) -> T + Send + 'static,
    ) -> Shown<T> {
        let limit = Duration::from_secs(5) * ci_factor();
        let title = test_name("box");
        let wide_title = wide(&title);
        let (sender, answer) = mpsc::channel();
        std::thread::spawn(move || sender.send(show(&title)));
        let start = Instant::now();
        let window = loop {
            // SAFETY: the title is NUL-terminated and outlives the call; the null says that any class will do.
            let window = unsafe { FindWindowW(null(), wide_title.as_ptr()) };
            if !window.is_null() {
                break window;
            }
            if let Ok(answer) = answer.try_recv() {
                skip("Windows refuses a message box here");
                return Shown::Refused(answer);
            }
            if start.elapsed() > limit {
                skip("no message box is found here");
                return Shown::Hidden;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        // The box can be found before Windows has finished it.
        let start = Instant::now();
        let default = loop {
            // SAFETY: `window` is the box; the message has no parameters and carries no pointer.
            let default = unsafe { SendMessageW(window, DM_GETDEFID, 0, 0) } as u32;
            if default >> 16 == DC_HASDEFID {
                break (default & 0xFFFF) as MESSAGEBOX_RESULT;
            }
            assert!(start.elapsed() < limit, "the box names no default button: {default:#x}");
            std::thread::sleep(Duration::from_millis(20));
        };
        // SAFETY: the call takes a window and a number, and gives a window or null.
        let owner = unsafe { GetWindow(window, GW_OWNER) };
        assert!(!owner.is_null(), "the box belongs to no window");
        // SAFETY: the call reads one flag of a window.
        assert_eq!(unsafe { IsWindowVisible(owner) }, 0, "the window that the box belongs to is shown");
        let start = Instant::now();
        while extended_style(window) & WS_EX_TOPMOST == 0 {
            // SAFETY: the call takes nothing and gives a window or null.
            let in_front = unsafe { GetForegroundWindow() } == window;
            let styles = format!("{:#x}, its owner's {:#x}", extended_style(window), extended_style(owner));
            let state = format!("its extended style is {styles}; it is in front: {in_front}");
            assert!(start.elapsed() < limit, "the box is not above the other windows: {state}");
            std::thread::sleep(Duration::from_millis(20));
        }
        let (message, id, name) = match button {
            Some(button) => (WM_COMMAND, button as usize, format!("WM_COMMAND with the id {button}")),
            None => (WM_CLOSE, 0, "WM_CLOSE".to_string()),
        };
        // SAFETY: `window` is the box; the message carries a button's id or nothing, and no pointer.
        let posted = unsafe { PostMessageW(window, message, id, 0) };
        assert_ne!(posted, 0, "{name} was not posted");
        let answer = answer.recv_timeout(limit).unwrap_or_else(|error| {
            // SAFETY: the call takes two numbers and gives a window or null, also for a box that is gone.
            let has = |id: &MESSAGEBOX_RESULT| !unsafe { GetDlgItem(window, *id) }.is_null();
            let ids: Vec<MESSAGEBOX_RESULT> = [IDOK, IDCANCEL].into_iter().filter(has).collect();
            let style = extended_style(window);
            panic!("no answer after {name}: {error}; of the ids 1 and 2 the box has {ids:?}, extended style {style:#x}")
        });
        // SAFETY: the call only reads whether the handle names a window.
        assert_eq!(unsafe { IsWindow(owner) }, 0, "the window that the box belonged to is still there");
        Shown::Pressed(default, answer)
    }

    #[test]
    fn only_yes_is_a_yes_and_no_is_the_default() {
        for (button, expected) in [(IDYES, true), (IDNO, false)] {
            match press(Some(button), |title| ask(title, "a question")) {
                Shown::Pressed(default, answer) => assert_eq!((default, answer), (IDNO, expected)),
                Shown::Refused(answer) => assert!(!answer, "a question nobody saw was answered with Yes"),
                Shown::Hidden => return,
            }
        }
    }

    #[test]
    fn tell_returns_once_its_box_is_closed() {
        press(None, |title| tell(title, "a sentence"));
    }
}
