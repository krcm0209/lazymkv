//! Windows' own message boxes, for what the desktop app says before it has a window and for the question before it
//! closes (its design, part 7). The sentences come from the caller.

use std::ptr::null_mut;

use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_DEFBUTTON2, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MESSAGEBOX_RESULT,
    MESSAGEBOX_STYLE,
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
/// other windows; MB_TOPMOST keeps it above them.
fn message_box(title: &str, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both texts are NUL-terminated and outlive the call, which only reads them; the null says that the box
    // belongs to no window.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), style | MB_SETFOREGROUND | MB_TOPMOST) }
}

#[cfg(test)]
mod tests {
    use std::ptr::null;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowLongW, PostMessageW, SendMessageW, DC_HASDEFID, DM_GETDEFID, GWL_EXSTYLE, IDNO,
        WM_COMMAND, WS_EX_TOPMOST,
    };

    use super::*;
    use crate::security::test_name;
    use crate::testutil::{ci_factor, skip};

    /// What became of a box.
    enum Shown<T> {
        /// A box came up and its button was pressed: the id of its default button, and the answer.
        Pressed(MESSAGEBOX_RESULT, T),
        /// Windows showed none and the call returned with this answer.
        Refused(T),
        /// None was found, and the call still waits.
        Hidden,
    }

    /// Shows a box with `show`, checks that it stays above other windows, and presses `button` in it, or its default
    /// button for None. When no box appears, a line says so.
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
            // SAFETY: as above; the call reads one number of the window.
            let above = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0;
            if default >> 16 == DC_HASDEFID && above {
                break (default & 0xFFFF) as MESSAGEBOX_RESULT;
            }
            assert!(start.elapsed() < limit, "default button {default:#x}, above other windows: {above}");
            std::thread::sleep(Duration::from_millis(20));
        };
        // SAFETY: as above; the message carries the button's id and no pointer.
        let posted = unsafe { PostMessageW(window, WM_COMMAND, button.unwrap_or(default) as usize, 0) };
        assert_ne!(posted, 0, "the message was not posted");
        Shown::Pressed(default, answer.recv_timeout(limit).expect("the box closes"))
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
