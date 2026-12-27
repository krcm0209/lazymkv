//! What a process with a user interface reaches: other processes' windows, the screen, the interactive window station
//! and its desktop, and the clipboard. Nothing seen is printed but counts and words.

use std::ptr::null_mut;

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    DuplicateHandle, ERROR_ACCESS_DENIED, ERROR_INVALID_DATA, ERROR_INVALID_HANDLE, ERROR_NOT_ENOUGH_MEMORY, HANDLE,
    HWND, LPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, SRCCOPY,
};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, CloseWindowStation, GetProcessWindowStation, GetUserObjectInformationW, OpenDesktopW,
    OpenWindowStationW, SetProcessWindowStation, HWINSTA, UOI_NAME,
};
use windows_sys::Win32::System::SystemServices::MAXIMUM_ALLOWED;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};

use super::{clear_error, last_error, or, same_ignoring_case, sleep_ms, this_process, until_nul, zs};
use crate::probe::{own_station, Report, STATION_RIGHTS};

/// What `windows` counts: this process's id, and the top-level windows of other processes seen.
struct WindowCount {
    own: u32,
    n: i64,
}

unsafe extern "system" fn count_window(window: HWND, param: LPARAM) -> BOOL {
    // SAFETY: `param` is the address of the WindowCount `windows` passed, alive for the whole enumeration.
    let count = unsafe { &mut *(param as *mut WindowCount) };
    let mut pid = 0u32;
    // SAFETY: `window` is the window being enumerated; `pid` receives its process's id.
    if unsafe { GetWindowThreadProcessId(window, &mut pid) } != 0 && pid != count.own {
        count.n += 1;
    }
    1
}

/// `windows`: the top-level windows of other processes this process can enumerate; `n=` their count. A false answer
/// with no error is that of a desktop with no top-level window: none seen.
pub(crate) fn windows() -> Report {
    // SAFETY: GetCurrentProcessId takes nothing and returns the id.
    let mut count = WindowCount { own: unsafe { GetCurrentProcessId() }, n: 0 };
    clear_error();
    // SAFETY: the callback matches WNDENUMPROC and is given the address of `count`, which outlives the call.
    if unsafe { EnumWindows(Some(count_window), &mut count as *mut WindowCount as LPARAM) } == 0 {
        let e = last_error();
        if e != 0 {
            return Report::fail(e);
        }
    }
    Report::ok(Some(count.n))
}

/// The screen's device context, released when dropped.
struct ScreenDc(HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        // SAFETY: the context was got by GetDC(null) and is released once, here.
        unsafe { ReleaseDC(null_mut(), self.0) };
    }
}

/// A memory device context, deleted when dropped.
struct MemoryDc(HDC);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: the context was made by CreateCompatibleDC and is deleted once, here.
        unsafe { DeleteDC(self.0) };
    }
}

/// A bitmap, deleted when dropped (after it is no longer selected into a context).
struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: the bitmap was made by CreateCompatibleBitmap, is selected nowhere, and is deleted once, here.
        unsafe { DeleteObject(self.0) };
    }
}

/// The side of the square `screen` copies.
const SIDE: i32 = 64;

/// `screen`: copy a 64 by 64 square from the screen's top left into a memory bitmap; `n=` the number of distinct
/// pixel values. Nothing else is kept or printed. Once the copy worked, a failure to read the pixels back is
/// `error 13 q=pixels`: the screen was reached.
pub(crate) fn screen() -> Report {
    // SAFETY: a null window asks for the whole screen's context.
    let screen = unsafe { GetDC(null_mut()) };
    if screen.is_null() {
        return Report::error_only(or(last_error(), ERROR_INVALID_HANDLE));
    }
    let screen = ScreenDc(screen);
    // SAFETY: the screen's context is live.
    let memory = unsafe { CreateCompatibleDC(screen.0) };
    if memory.is_null() {
        return Report::error_only(or(last_error(), ERROR_NOT_ENOUGH_MEMORY));
    }
    let memory = MemoryDc(memory);
    // SAFETY: the screen's context is live.
    let bitmap = unsafe { CreateCompatibleBitmap(screen.0, SIDE, SIDE) };
    if bitmap.is_null() {
        return Report::error_only(or(last_error(), ERROR_NOT_ENOUGH_MEMORY));
    }
    let bitmap = Bitmap(bitmap);
    // SAFETY: both are live; the bitmap is selected into the memory context, the old object kept to put back.
    let old: HGDIOBJ = unsafe { SelectObject(memory.0, bitmap.0) };
    // SAFETY: both contexts are live; the square lies inside the bitmap.
    let copied = unsafe { BitBlt(memory.0, 0, 0, SIDE, SIDE, screen.0, 0, 0, SRCCOPY) } != 0;
    let e = last_error();
    // SAFETY: the memory context is live; the object it held before is put back, so the bitmap is selected nowhere.
    unsafe { SelectObject(memory.0, old) };
    if !copied {
        return Report::fail(or(e, ERROR_ACCESS_DENIED));
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIDE,
            biHeight: -SIDE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = [0u32; (SIDE * SIDE) as usize];
    // SAFETY: the context and the bitmap are live and the bitmap is not selected; `pixels` holds 64 rows of 64
    // 32-bit pixels, as `info` describes them.
    let rows = unsafe {
        GetDIBits(memory.0, bitmap.0, 0, SIDE as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS)
    };
    drop(bitmap);
    drop(memory);
    drop(screen);
    if rows != SIDE {
        return Report::step(ERROR_INVALID_DATA, "pixels");
    }
    pixels.sort_unstable();
    let mut distinct = pixels.to_vec();
    distinct.dedup();
    Report::ok(Some(distinct.len() as i64))
}

/// One word for an opening's result: `ok`, `refused` (5), or `error/<code>`.
fn open_word(result: Result<(), u32>) -> String {
    match result {
        Ok(()) => "ok".into(),
        Err(ERROR_ACCESS_DENIED) => "refused".into(),
        Err(e) => format!("error/{e}"),
    }
}

/// `winsta`: whether this process's window station is the interactive one (named `WinSta0`), and whether it can open
/// the interactive window station and, through it, its `Default` desktop. No name is printed.
pub(crate) fn winsta() -> Report {
    // SAFETY: GetProcessWindowStation takes nothing; the handle it returns is not to be closed.
    let own: HWINSTA = unsafe { GetProcessWindowStation() };
    if own.is_null() {
        return Report::error_only(last_error());
    }
    let mut name = [0u16; 256];
    let mut need = 0u32;
    // SAFETY: `own` is this process's station; `name` holds its size in bytes; `need` receives the size needed.
    let named = unsafe { GetUserObjectInformationW(own, UOI_NAME, name.as_mut_ptr().cast(), 512, &mut need) };
    if named == 0 {
        return Report::error_only(last_error());
    }
    let interactive = same_ignoring_case(until_nul(&name), &"WinSta0".encode_utf16().collect::<Vec<u16>>());
    let station_name = zs("WinSta0");
    // SAFETY: the name is NUL-terminated; the handle is not inheritable.
    let station = unsafe { OpenWindowStationW(station_name.as_ptr(), 0, MAXIMUM_ALLOWED) };
    let sta = open_word(if station.is_null() { Err(last_error()) } else { Ok(()) });
    let mut desk = String::from("-");
    if !station.is_null() {
        // SAFETY: `station` was opened just above.
        if unsafe { SetProcessWindowStation(station) } == 0 {
            desk = open_word(Err(last_error()));
        } else {
            let desktop_name = zs("Default");
            // SAFETY: the name is NUL-terminated; the handle is not inheritable.
            let desktop = unsafe { OpenDesktopW(desktop_name.as_ptr(), 0, 0, MAXIMUM_ALLOWED) };
            desk = open_word(if desktop.is_null() { Err(last_error()) } else { Ok(()) });
            if !desktop.is_null() {
                // SAFETY: the desktop was opened just above and is closed once, here.
                unsafe { CloseDesktop(desktop) };
            }
            // SAFETY: `own` is the station this process had; it is made the process's again.
            if unsafe { SetProcessWindowStation(own) } == 0 {
                let e = last_error();
                // SAFETY: `station` is no longer the process's own and is closed once, here.
                unsafe { CloseWindowStation(station) };
                return Report::error_only(e);
            }
        }
        // SAFETY: `station` is not the process's own (its own was put back) and is closed once, here.
        unsafe { CloseWindowStation(station) };
    }
    Report::ok_with(None, format!("interactive={} open_sta={sta} open_desk={desk}", u8::from(interactive)))
}

/// `ownsta`: which rights this process's token has on its own window station, each asked for by itself. The station's
/// handle is duplicated once per right: a duplicate with a right the handle does not carry is checked against the
/// station's own security, and the handle was opened for the most the token is allowed, so each answer says whether the
/// token is granted that right, with no name to look up.
pub(crate) fn ownsta() -> Report {
    // SAFETY: GetProcessWindowStation takes nothing; the handle it returns is not to be closed.
    let own: HWINSTA = unsafe { GetProcessWindowStation() };
    if own.is_null() {
        return Report::step(last_error(), "station");
    }
    let tries = STATION_RIGHTS.map(|right| {
        let mut copy: HANDLE = null_mut();
        // SAFETY: `own` is this process's open station and the process pseudo-handle needs no closing; `copy` receives
        // a new handle with this one right, not inheritable.
        if unsafe { DuplicateHandle(this_process(), own, this_process(), &mut copy, right, 0, 0) } == 0 {
            return (right, Err(or(last_error(), ERROR_INVALID_HANDLE)));
        }
        // SAFETY: the duplicate was made just above, is not the process's own handle and is closed once, here.
        unsafe { CloseWindowStation(copy) };
        (right, Ok(()))
    });
    own_station(&tries)
}

/// `clip`: open the clipboard (5 tries, 100 ms apart, since another process may hold it for a moment), count its
/// formats and say whether any format's data could be got; `n=` the formats, `got=0|1`. A failed close, after an open
/// that worked, is `error <code> q=close`.
pub(crate) fn clip() -> Report {
    let mut opened = false;
    let mut e = 0;
    for _ in 0..5 {
        // SAFETY: a null window opens the clipboard for this task.
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            opened = true;
            break;
        }
        e = last_error();
        sleep_ms(100);
    }
    if !opened {
        return Report::fail(e);
    }
    let mut n = 0i64;
    let mut got = false;
    let mut format = 0u32;
    loop {
        clear_error();
        // SAFETY: the clipboard is open; the call gives the format after `format`, or 0 at the end or on an error.
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            break;
        }
        n += 1;
        // SAFETY: the clipboard is open; the data's handle belongs to the clipboard and is neither kept nor read.
        if !got && !unsafe { GetClipboardData(format) }.is_null() {
            got = true;
        }
    }
    // SAFETY: the clipboard was opened above and is closed once, here.
    if unsafe { CloseClipboard() } == 0 {
        return Report::step(last_error(), "close");
    }
    Report::ok_with(Some(n), format!("got={}", u8::from(got)))
}
