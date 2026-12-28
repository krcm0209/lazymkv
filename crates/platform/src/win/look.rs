//! Windows' look for the desktop app (its design, part 5.2): the colors of a contrast theme, the size of text, and a
//! watch on that size. A change of the colors reaches the app through `WinTray`'s window; nothing Microsoft writes
//! promises such a message for the size of text, so its registry key is watched.

use std::io;
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::mpsc;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::Graphics::Gdi::{
    GetSysColor, COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, SYS_COLOR_INDEX,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY,
    REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_NOTIFY_FILTER, RRF_RT_REG_DWORD,
};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETHIGHCONTRAST};

use super::pipe::manual_event;
use super::{came, wide, Listener};
use crate::look::{from_colorref, text_percent, SystemColors, SystemLook};

/// The key below `HKEY_CURRENT_USER` that holds the size of text.
const TEXT_SIZE_KEY: &str = r"Software\Microsoft\Accessibility";
/// Its value with the size in percent, a number that can be missing until the user first changes the size.
const TEXT_SIZE_VALUE: &str = "TextScaleFactor";

/// Windows' look now. What Windows does not tell counts as not set: no contrast theme, text at 100 percent.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub fn system_look() -> SystemLook {
    SystemLook { text_percent: text_size(TEXT_SIZE_KEY), contrast: contrast_theme_on().then(system_colors) }
}

/// Whether a contrast theme is on.
fn contrast_theme_on() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW { cbSize: size, ..Default::default() };
    // SAFETY: `contrast` is a HIGHCONTRASTW with its own size in `cbSize`, the structure SPI_GETHIGHCONTRAST writes;
    // the text it then points at is Windows' own and is not read.
    let read = unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&mut contrast as *mut HIGHCONTRASTW).cast(), 0)
    };
    read != 0 && contrast.dwFlags & HCF_HIGHCONTRASTON != 0
}

/// Windows' colors now.
fn system_colors() -> SystemColors {
    let color = |index: SYS_COLOR_INDEX| {
        // SAFETY: GetSysColor takes an index and returns a color.
        from_colorref(unsafe { GetSysColor(index) })
    };
    SystemColors {
        window: color(COLOR_WINDOW),
        window_text: color(COLOR_WINDOWTEXT),
        hot_light: color(COLOR_HOTLIGHT),
        highlight: color(COLOR_HIGHLIGHT),
        highlight_text: color(COLOR_HIGHLIGHTTEXT),
        gray_text: color(COLOR_GRAYTEXT),
        button_face: color(COLOR_BTNFACE),
        button_text: color(COLOR_BTNTEXT),
    }
}

/// The size of text in percent as the key `key` below `HKEY_CURRENT_USER` holds it (`look::text_percent`).
fn text_size(key: &str) -> u32 {
    let (key, value) = (wide(key), wide(TEXT_SIZE_VALUE));
    let mut number = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: both names are NUL-terminated and outlive the call; `number` holds the `size` bytes passed, which is all
    // a REG_DWORD has, the one type the flag lets through; the type pointer may be null.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut number as *mut u32).cast(),
            &mut size,
        )
    };
    text_percent((status == ERROR_SUCCESS).then_some(number))
}

/// A watch on Windows' size of text, on a thread of its own. Dropping it ends and joins the thread. `on_change` runs on
/// that thread, so it must neither drop this value nor wait for the thread that drops it.
/// Def: the desktop app's shell, task 4. Use: the same, task 9.
pub struct TextSizeWatch {
    _listener: Listener,
}

impl TextSizeWatch {
    /// Calls `on_change` each time the size of text that `system_look` gives has changed. Read the look after this
    /// call, so that no change falls between the two. Err is Windows' error for the first watch. Should Windows refuse
    /// a later one, the thread ends and no more changes are told.
    /// Def: the desktop app's shell, task 4. Use: the same, task 9.
    pub fn new(on_change: Box<dyn Fn() + Send>) -> io::Result<TextSizeWatch> {
        TextSizeWatch::on_key(TEXT_SIZE_KEY, on_change)
    }

    /// `new`, on the key `key` below `HKEY_CURRENT_USER`.
    fn on_key(key: &str, on_change: Box<dyn Fn() + Send>) -> io::Result<TextSizeWatch> {
        let key = key.to_string();
        let (report, started) = mpsc::channel();
        let listener = Listener::start("lazymkv-text-size", move |stop| watch(&key, stop, &on_change, &report))?;
        match started.recv() {
            Ok(Ok(())) => Ok(TextSizeWatch { _listener: listener }),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(io::Error::other("the thread for the size of text ended before it watched")),
        }
    }
}

/// The watching thread. `report` gets what became of the first watch. The size is read after each watch is set, so a
/// change between the two is seen, and compared, since the watch also tells of the key's other values.
fn watch(key: &str, stop: &OwnedHandle, on_change: &dyn Fn(), report: &mpsc::Sender<io::Result<()>>) {
    let mut watched = match Watched::new(key) {
        Ok(watched) => watched,
        Err(error) => {
            let _ = report.send(Err(error));
            return;
        }
    };
    let mut last = text_size(key);
    let _ = report.send(Ok(()));
    while came(stop, &watched.change) {
        watched = match Watched::new(key) {
            Ok(watched) => watched,
            Err(_) => return,
        };
        let now = text_size(key);
        if now != last {
            last = now;
            on_change();
        }
    }
}

/// One watch on a registry key. It tells of one change; the next one needs a new watch. Each has an event of its own,
/// since Windows also sets the event when the key is closed.
struct Watched {
    /// Set at the first change.
    change: OwnedHandle,
    /// Open for as long as the watch is wanted.
    _key: Key,
}

impl Watched {
    /// A watch on the values of `key` below `HKEY_CURRENT_USER`. While there is no such key, as can be until the user
    /// first changes the size, it is a watch on the key above it, which tells when a key is made there.
    fn new(key: &str) -> io::Result<Watched> {
        if let Some(watched) = Watched::on(key, REG_NOTIFY_CHANGE_LAST_SET)? {
            return Ok(watched);
        }
        let above = key.rsplit_once('\\').map_or("", |(above, _)| above);
        let above = Watched::on(above, REG_NOTIFY_CHANGE_NAME)?.ok_or(io::ErrorKind::NotFound)?;
        // The key may have been made between the two.
        Ok(Watched::on(key, REG_NOTIFY_CHANGE_LAST_SET)?.unwrap_or(above))
    }

    /// A watch for the changes `filter` names on the key `key` itself; None when there is no such key.
    fn on(key: &str, filter: REG_NOTIFY_FILTER) -> io::Result<Option<Watched>> {
        let Some(key) = Key::open(key)? else {
            return Ok(None);
        };
        let change = manual_event()?;
        // SAFETY: the key is open with KEY_NOTIFY and the event is open, and the call takes no other pointer; Windows
        // keeps the event itself for as long as it may set it. The 0 leaves the keys below out, and the 1 asks for the
        // event instead of a wait.
        let status = unsafe { RegNotifyChangeKeyValue(key.0, 0, filter, change.as_raw_handle(), 1) };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        Ok(Some(Watched { change, _key: key }))
    }
}

/// An open registry key, closed on drop.
struct Key(HKEY);

impl Key {
    /// The key `key` below `HKEY_CURRENT_USER`, opened to be watched and for nothing else; None when there is none.
    fn open(key: &str) -> io::Result<Option<Key>> {
        let key = wide(key);
        let mut opened: HKEY = null_mut();
        // SAFETY: the name is NUL-terminated and outlives the call, which writes the key's handle to `opened`.
        match unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_NOTIFY, &mut opened) } {
            ERROR_SUCCESS => Ok(Some(Key(opened))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            error => Err(io::Error::from_raw_os_error(error as i32)),
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key came from this value's RegOpenKeyExW and is closed once, here.
        unsafe { RegCloseKey(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Duration;

    use super::*;
    use crate::security::test_name;
    use crate::testutil::{ci_factor, within};

    /// The longest wait for something that must happen.
    fn limit() -> Duration {
        Duration::from_secs(5) * ci_factor()
    }

    /// Runs Windows' own reg.exe, so that a change comes from another program, as the one of Windows' settings does.
    fn reg(arguments: &[&str]) {
        let output = Command::new("reg").args(arguments).output().expect("reg.exe starts");
        assert!(output.status.success(), "reg {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
    }

    /// A key of one test below `HKEY_CURRENT_USER`, deleted with all below it on drop.
    struct Scratch {
        name: String,
        /// The key below it that stands for the one with the size of text; it is not made yet.
        key: String,
    }

    impl Scratch {
        fn new() -> Scratch {
            let name = format!(r"Software\{}", test_name("text-size"));
            reg(&["add", &format!(r"HKCU\{name}"), "/f"]);
            Scratch { key: format!(r"{name}\Accessibility"), name }
        }

        /// Sets the value `value` of the key to `number`, and makes the key when it is not there.
        fn set(&self, value: &str, number: u32) {
            let key = format!(r"HKCU\{}", self.key);
            reg(&["add", &key, "/v", value, "/t", "REG_DWORD", "/d", &number.to_string(), "/f"]);
        }

        /// A watch on the key, and the size it finds at each change it tells of.
        fn watch(&self) -> (TextSizeWatch, Receiver<u32>) {
            let (sender, sizes) = mpsc::channel();
            let key = self.key.clone();
            let on_change = Box::new(move || {
                let _ = sender.send(text_size(&key));
            });
            (TextSizeWatch::on_key(&self.key, on_change).expect("the watch starts"), sizes)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = Command::new("reg").args(["delete", &format!(r"HKCU\{}", self.name), "/f"]).output();
        }
    }

    /// Fails when `sizes` holds or gets one more change.
    fn expect_no_more(sizes: &Receiver<u32>) {
        assert_eq!(sizes.recv_timeout(Duration::from_millis(500)), Err(RecvTimeoutError::Timeout));
    }

    #[test]
    fn the_look_of_this_pc_is_read() {
        let look = system_look();
        assert!((100..=225).contains(&look.text_percent), "{}", look.text_percent);
        assert_eq!(look.contrast.is_some(), contrast_theme_on());
    }

    /// Black and white are far apart in each theme of Windows; two equal colors would mean that none was read.
    #[test]
    fn windows_colors_are_read() {
        let colors = system_colors();
        assert_ne!(colors.window, colors.window_text);
    }

    #[test]
    fn a_changed_size_is_told_once() {
        let scratch = Scratch::new();
        scratch.set(TEXT_SIZE_VALUE, 100);
        let (watch, sizes) = scratch.watch();
        for size in [150, 125] {
            scratch.set(TEXT_SIZE_VALUE, size);
            assert_eq!(sizes.recv_timeout(limit()), Ok(size));
        }
        // Neither the same size again nor another value of the key is a change of the size.
        scratch.set(TEXT_SIZE_VALUE, 125);
        scratch.set("Other", 1);
        expect_no_more(&sizes);
        within(limit(), move || drop(watch));
    }

    /// On a PC whose user never changed the size, Windows has not made the key yet.
    #[test]
    fn a_key_that_is_made_later_is_found() {
        let scratch = Scratch::new();
        assert_eq!(text_size(&scratch.key), 100);
        let (watch, sizes) = scratch.watch();
        for size in [150, 175] {
            scratch.set(TEXT_SIZE_VALUE, size);
            assert_eq!(sizes.recv_timeout(limit()), Ok(size));
        }
        expect_no_more(&sizes);
        within(limit(), move || drop(watch));
    }

    #[test]
    fn a_watch_that_cannot_start_is_an_error() {
        let key = format!(r"Software\{}\Accessibility", test_name("text-size"));
        let error = TextSizeWatch::on_key(&key, Box::new(|| {})).err().expect("neither key is there");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn the_watch_on_this_pcs_own_key_starts_and_ends() {
        let watch = TextSizeWatch::new(Box::new(|| {})).expect("the watch starts");
        within(limit(), move || drop(watch));
    }
}
