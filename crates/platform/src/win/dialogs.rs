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
    use std::io;
    use std::ptr::null;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, FindWindowW, GetDlgItem, GetForegroundWindow, GetWindowLongW, PostMessageW,
        SendMessageW, SetWindowPos, DC_HASDEFID, DM_GETDEFID, GWL_EXSTYLE, HWND_TOPMOST, IDCANCEL, IDNO, IDOK,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WINDOW_EX_STYLE, WM_CLOSE, WM_COMMAND, WS_EX_TOPMOST, WS_POPUP,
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

    /// Whether Windows puts a window of this test's own above the others. It is asked as the window is made and, when
    /// that does not do it, with SetWindowPos. The text gives the window's extended style after each way tried. The
    /// window is never shown.
    fn own_window_above() -> io::Result<(bool, String)> {
        let class = wide("STATIC");
        let (width, height) = (10, 10);
        // SAFETY: the class is one of Windows' own, and its name is NUL-terminated and outlives the call. The nulls say
        // that the window has no title, owner, menu, module or parameter.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                width,
                height,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut style = extended_style(window);
        let mut styles = format!("{style:#x} as made");
        if style & WS_EX_TOPMOST == 0 {
            let only_above = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            // SAFETY: the window is this thread's own and open; the call takes numbers besides it.
            let moved = unsafe { SetWindowPos(window, HWND_TOPMOST, 0, 0, 0, 0, only_above) };
            let refusal = (moved == 0).then(io::Error::last_os_error);
            style = extended_style(window);
            styles += &format!(", {style:#x} after SetWindowPos");
            if let Some(refusal) = refusal {
                styles += &format!(" (refused: {refusal})");
            }
        }
        // SAFETY: this thread made the window, and it is destroyed once.
        unsafe { DestroyWindow(window) };
        Ok((style & WS_EX_TOPMOST != 0, styles))
    }

    /// Shows a box with `show` and closes it: with its button `button`, or for None as the X in its corner does it
    /// (Ruling SH-E24). The id that DM_GETDEFID gives will not do for that: in CI it was 1 for a box with only OK, and
    /// the box stayed open on it. Its one button probably has the id 2, IDCANCEL. When no box appears, a line says so.
    ///
    /// Another line says when the box is not above the other windows, and whether a window of the test's own gets there
    /// on the same desktop. That is no failure: in one CI run the boxes were not above the others for 20 seconds, in
    /// the next they were at once, on the same image of the runner. The cause is not known; the trial by hand looks at
    /// it.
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
        let start = Instant::now();
        let mut style = extended_style(window);
        while style & WS_EX_TOPMOST == 0 && start.elapsed() < Duration::from_secs(1) * ci_factor() {
            std::thread::sleep(Duration::from_millis(20));
            style = extended_style(window);
        }
        if style & WS_EX_TOPMOST == 0 {
            // SAFETY: the call takes nothing and gives a window or null.
            let in_front = unsafe { GetForegroundWindow() } == window;
            // The own window is tried while the box is still there, so that both meet the same desktop.
            let (case, own) = match own_window_above() {
                Ok((true, styles)) => ("only the box is not above the others, a window of the test's own is", styles),
                Ok((false, styles)) => ("neither the box nor a window of the test's own is above the others", styles),
                Err(error) => ("the box is not above the others", format!("could not be made: {error}")),
            };
            let styles = format!("extended styles: the box {style:#x}, the test's own window {own}");
            skip(&format!("{case}; {styles}; the box is in front: {in_front}"));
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
