//! What GPUI leaves out in a window whose top bar the program draws itself (the desktop app's design, part 5.2). Every
//! message of the window comes here first. GPUI still gets it, and its answer holds, but for the few cases below.
//! What is decided in them is in `crate::top_bar`, which every system tests.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    VK_XBUTTON1, VK_XBUTTON2,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, InSendMessageEx, IsZoomed, SetWindowPos, WindowFromPoint, ISMEX_NOSEND, SM_CXPADDEDBORDER,
    SM_CXSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, WM_DPICHANGED, WM_MOUSEMOVE, WM_NCDESTROY,
    WM_NCHITTEST, WM_NCMOUSELEAVE,
};

use super::window::shown_window;
use crate::top_bar::{area_of, filling, move_before, moved_down, part_at, Area, Mouse};

/// Tells `procedure` on a window from any other that a program could put there with the same function. There is none.
const NUMBER: usize = 1;

thread_local! {
    /// The mouse in this thread's window. The app has one window at a time.
    static MOUSE: Mouse = Mouse::default();
}

/// Completes this thread's window until it is destroyed: Windows hears at once what is under the mouse, the window's
/// three buttons get all of their box, what the mouse rests on stays lit, and a new scale of the screen does not push
/// the buttons off it. It is for the thread that has the window, once for each window, when it has opened. False when
/// there is no window or Windows refuses: then all goes on as GPUI has it.
/// Def: the desktop app's shell, task 10b. Use: the same.
pub fn complete_top_bar() -> bool {
    shown_window().is_some_and(complete)
}

fn complete(window: HWND) -> bool {
    // SAFETY: the window is this thread's, as the call asks for. `procedure` is a function of the program, so it is
    // there as long as any window, and the number that goes with it is no address.
    unsafe { SetWindowSubclass(window, Some(procedure), NUMBER, 0) != 0 }
}

/// PROOF, not to be kept: both cures are off.
const REPAIRED: bool = false;

/// Gets the messages of a window that `complete` was called with, on the window's thread.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _number: usize,
    _kept: usize,
) -> LRESULT {
    // What GPUI answers, for the message as it came or with another place in it.
    // SAFETY: Windows called this function for a message of `window`, and only then the call is allowed. `lparam` is
    // the one that came with it, or for WM_NCHITTEST another place on the screen, which is no address.
    let pass_on = |lparam| unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if let Some(area) = area_of(message) {
        MOUSE.with(|mouse| mouse.is_in(area));
    }
    match message {
        WM_NCHITTEST => {
            if let Some(place) = move_to_tell(window, lparam).filter(|_| REPAIRED) {
                // SAFETY: as for `pass_on`, with a message that carries a place in the window and no address. The 0
                // says that no button of the mouse is down, which `move_to_tell` has made sure of.
                unsafe { DefSubclassProc(window, WM_MOUSEMOVE, 0, place) };
            }
            part_at(pass_on(lparam), || {
                // SAFETY: the call reads a number of this window.
                let strip = frame(unsafe { GetDpiForWindow(window) }) + 1;
                pass_on(moved_down(lparam, strip))
            })
        }
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
            let still_here = is_under_the_mouse(window);
            match MOUSE.with(|mouse| mouse.left(still_here)) {
                Some(area) if tell_when_the_mouse_leaves(window, area) => 0,
                _ => pass_on(lparam),
            }
        }
        WM_DPICHANGED => {
            let answer = pass_on(lparam);
            // SAFETY: the call reads a window of this thread.
            if REPAIRED && unsafe { IsZoomed(window) } != 0 {
                fill_the_screen(window, wparam as u32 & 0xFFFF);
            }
            answer
        }
        WM_NCDESTROY => {
            // SAFETY: as in `complete`, with the same function and number. Windows allows it from inside `procedure`,
            // and wants it before the window is gone; the message still goes on to GPUI.
            unsafe { RemoveWindowSubclass(window, Some(procedure), NUMBER) };
            pass_on(lparam)
        }
        _ => pass_on(lparam),
    }
}

/// The move of the mouse that GPUI is told of before it is asked for the part of the window at `asked`.
fn move_to_tell(window: HWND, asked: LPARAM) -> Option<LPARAM> {
    // SAFETY: the call reads what this thread is at. The null is what Windows wants there.
    let by_another_thread = unsafe { InSendMessageEx(null()) } != ISMEX_NOSEND;
    if !MOUSE.with(|mouse| mouse.may_be_told(by_another_thread, a_button_is_down())) {
        return None;
    }
    let (mut mouse, mut corner) = (POINT::default(), POINT::default());
    // SAFETY: both places outlive the calls, which write one POINT each. The window's is the corner of its inside.
    let known = unsafe { GetCursorPos(&mut mouse) != 0 && ClientToScreen(window, &mut corner) != 0 };
    known.then(|| move_before(asked, (mouse.x, mouse.y), (corner.x, corner.y))).flatten()
}

/// Whether one of the mouse's buttons is down, by the messages that this thread has taken so far. So it is down here
/// as long as it is for GPUI, and not as long as the hand holds it.
fn a_button_is_down() -> bool {
    let buttons = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2];
    // SAFETY: the call takes a number and gives one, which is below zero for a key that is down.
    buttons.into_iter().any(|button| unsafe { GetKeyState(button.into()) } < 0)
}

/// Whether the mouse is over this window now, and nothing lies between them, such as a menu or the places that Windows
/// offers on Maximize.
fn is_under_the_mouse(window: HWND) -> bool {
    let mut place = POINT::default();
    // SAFETY: `place` outlives the first call, which writes one POINT. The second takes it as two numbers. Meanwhile
    // `procedure` is asked for the part there and uses `MOUSE` too, of which only cells change.
    let finds = || unsafe { GetCursorPos(&mut place) != 0 && WindowFromPoint(place) == window };
    MOUSE.with(|mouse| mouse.look(finds))
}

/// Asks Windows to tell the window once when the mouse leaves this kind of area. False when Windows refuses.
fn tell_when_the_mouse_leaves(window: HWND, area: Area) -> bool {
    let mut asked = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: match area {
            Area::Inside => TME_LEAVE,
            Area::Frame => TME_LEAVE | TME_NONCLIENT,
        },
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // SAFETY: `asked` outlives the call and says how large it is.
    unsafe { TrackMouseEvent(&mut asked) != 0 }
}

/// Puts a window that fills the screen where Windows itself would put it on a screen with this scale. At a new scale
/// GPUI gives such a window the screen without the taskbar and nothing more, but still takes the window's frame off
/// what it draws in. So Close would be cut off by the screen's edge, and the other edges would show what is behind.
fn fill_the_screen(window: HWND, dpi: u32) {
    let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: `screen` outlives the call and says how large it is. The other call reads the window and gives the screen
    // that is nearest, so there is always one.
    if unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen) } == 0 {
        return;
    }
    let RECT { left, top, right, bottom } = screen.rcWork;
    let [left, top, width, height] = filling([left, top, right, bottom], frame(dpi));
    let how = SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: the window is this thread's, and with SWP_NOZORDER no other one is named. Before the call returns GPUI is
    // told of the new size, which it can be here: it is done with the message of the new scale.
    unsafe { SetWindowPos(window, null_mut(), left, top, width, height, how) };
}

/// How wide the edge is by which the mouse changes a window's size, in pixels of a screen with this scale. GPUI
/// reckons in the same way, and says of one row more that it is the edge.
fn frame(dpi: u32) -> i32 {
    // SAFETY: both calls take two numbers and give one.
    unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::Once;
    use std::thread;
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetWindowRect, PeekMessageW, RegisterClassW,
        SendMessageTimeoutW, SendMessageW, SetCursorPos, HTCAPTION, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, HTTOP,
        HTTOPRIGHT, HWND_TOPMOST, MSG, PM_REMOVE, SMTO_NORMAL, SWP_NOSIZE, SWP_SHOWWINDOW, WINDOW_STYLE,
        WM_LBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEWHEEL, WM_NCLBUTTONDOWN, WM_NCMOUSEMOVE, WM_NCRBUTTONUP,
        WM_NCXBUTTONDBLCLK, WM_RBUTTONUP, WM_XBUTTONDBLCLK, WNDCLASSW, WS_MAXIMIZE, WS_OVERLAPPEDWINDOW, WS_POPUP,
    };

    use super::super::wide;
    use super::*;
    use crate::testutil::skip;
    use crate::top_bar::{as_message, place_in, CLOSE, MAXIMIZE, MINIMIZE, TOP, TOP_RIGHT};

    thread_local! {
        /// How often `like_gpui` was told that the mouse has left.
        static LEFT: Cell<u32> = const { Cell::new(0) };
        /// How far from the left of the window the mouse is by the last move that `like_gpui` was told of.
        static TOLD: Cell<i32> = const { Cell::new(0) };
        /// How often `like_gpui` was asked for the part at a place.
        static ASKED: Cell<u32> = const { Cell::new(0) };
    }

    /// Places in the window of the tests, below the strip at its top: on the bar's ground and on Close.
    const GROUND: (i32, i32) = (100, 30);
    const ON_CLOSE: (i32, i32) = (376, 30);

    /// Answers as GPUI does for a window that is 400 pixels wide, with Close in its last 48: for the strip at the top
    /// by the place it is asked for, and below by the last move it was told of. It puts itself where GPUI puts a window
    /// that fills the screen when the scale changes.
    unsafe extern "system" fn like_gpui(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_NCHITTEST => {
                ASKED.set(ASKED.get() + 1);
                let (x, y) = place_in(lparam);
                let mut asked = POINT { x, y };
                // SAFETY: `asked` outlives the call, which reads and writes one POINT. The other calls read a number.
                let strip = unsafe {
                    ScreenToClient(window, &mut asked);
                    0..=frame(GetDpiForWindow(window))
                };
                match (strip.contains(&asked.y), asked.x) {
                    (true, 384..) => TOP_RIGHT,
                    (true, _) => TOP,
                    _ if TOLD.get() >= 352 => CLOSE,
                    _ => HTCAPTION as isize,
                }
            }
            WM_MOUSEMOVE => {
                TOLD.set(place_in(lparam).0);
                0
            }
            WM_NCMOUSEMOVE => 0,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_WINDOWPOSCHANGING
            | windows_sys::Win32::UI::WindowsAndMessaging::WM_WINDOWPOSCHANGED => {
                let place = lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::WINDOWPOS;
                // SAFETY: the message carries the address of a WINDOWPOS.
                let say = |when: &str| unsafe {
                    let p = &*place;
                    println!("PROBE   {message:#x} {when}: {} {} {} {} flags {:#x}", p.x, p.y, p.cx, p.cy, p.flags);
                };
                say("before");
                let answer = unsafe { DefWindowProcW(window, message, wparam, lparam) };
                say("after");
                answer
            }
            WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
                LEFT.set(LEFT.get() + 1);
                0
            }
            WM_DPICHANGED => {
                let [left, top, right, bottom] = work_area(window);
                let how = SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE;
                // SAFETY: the window is this thread's, and with SWP_NOZORDER no other one is named.
                let done = unsafe { SetWindowPos(window, null_mut(), left, top, right - left, bottom - top, how) };
                println!("PROBE   SetWindowPos {done} {}", std::io::Error::last_os_error());
                0
            }
            // SAFETY: Windows called this function with exactly these values.
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }

    /// The edges of the window's screen without the taskbar: left, top, right and bottom.
    fn work_area(window: HWND) -> [i32; 4] {
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: as in `fill_the_screen`.
        let known = unsafe { GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut screen) };
        assert_ne!(known, 0, "{}", std::io::Error::last_os_error());
        edges(screen.rcWork)
    }

    fn edges(RECT { left, top, right, bottom }: RECT) -> [i32; 4] {
        [left, top, right, bottom]
    }

    /// A window of this thread that answers as `like_gpui` does, not shown.
    fn window(style: WINDOW_STYLE) -> HWND {
        static CLASS: Once = Once::new();
        let name = wide("lazymkv-test-top-bar");
        // SAFETY: a null name asks for the program itself.
        let module = unsafe { GetModuleHandleW(null()) };
        CLASS.call_once(|| {
            let class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(like_gpui),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: module,
                hIcon: null_mut(),
                hCursor: null_mut(),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: name.as_ptr(),
            };
            // SAFETY: `class` and the name it points at outlive the call, which copies them, and the procedure is a
            // function of the program.
            assert_ne!(unsafe { RegisterClassW(&class) }, 0, "{}", std::io::Error::last_os_error());
        });
        // SAFETY: the name is NUL-terminated and outlives the call. The nulls say that the window has no title, owner,
        // menu or parameter.
        let window = unsafe {
            CreateWindowExW(0, name.as_ptr(), null(), style, 0, 0, 400, 300, null_mut(), null_mut(), module, null())
        };
        assert!(!window.is_null(), "{}", std::io::Error::last_os_error());
        window
    }

    fn destroy(window: HWND) {
        // SAFETY: the window was made on this thread and is destroyed once.
        assert_ne!(unsafe { DestroyWindow(window) }, 0, "{}", std::io::Error::last_os_error());
    }

    #[test]
    fn the_parts_have_windows_own_numbers() {
        let windows = [HTTOP, HTTOPRIGHT, HTMINBUTTON, HTMAXBUTTON, HTCLOSE].map(|part| part as isize);
        assert_eq!([TOP, TOP_RIGHT, MINIMIZE, MAXIMIZE, CLOSE], windows);
    }

    #[test]
    fn the_mouses_messages_have_windows_own_numbers() {
        for message in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_RBUTTONUP, WM_XBUTTONDBLCLK] {
            assert_eq!(area_of(message), Some(Area::Inside), "{message}");
        }
        for message in [WM_NCMOUSEMOVE, WM_NCLBUTTONDOWN, WM_NCRBUTTONUP, WM_NCXBUTTONDBLCLK] {
            assert_eq!(area_of(message), Some(Area::Frame), "{message}");
        }
        for message in [WM_MOUSEWHEEL, WM_MOUSEHWHEEL, WM_MOUSELEAVE, WM_NCMOUSELEAVE] {
            assert_eq!(area_of(message), None, "{message}");
        }
    }

    #[test]
    fn close_has_the_strip_above_it_too() {
        // It is at the screen's corner and has no frame, so a place of the screen is the same place in the window.
        let window = window(WS_POPUP);
        let places = [(100, 2), (360, 2), (390, 2), (360, 30), (100, 30)];
        let parts = |places: [(i32, i32); 5]| places.map(|place| part_after_move(window, place, place));
        let bar = HTCAPTION as isize;
        assert_eq!(parts(places), [TOP, TOP, TOP_RIGHT, CLOSE, bar]);
        assert!(complete(window));
        assert_eq!(parts(places), [TOP, CLOSE, CLOSE, CLOSE, bar]);
        destroy(window);
    }

    /// What the window says of `asked`, a place of the screen, after it was told of the mouse at `told`, a place in it.
    fn part_after_move(window: HWND, told: (i32, i32), asked: (i32, i32)) -> isize {
        // SAFETY: the window is this thread's, and both messages carry a place and no address.
        unsafe {
            SendMessageW(window, WM_MOUSEMOVE, 0, as_message(told.0, told.1));
            SendMessageW(window, WM_NCHITTEST, 0, as_message(asked.0, asked.1))
        }
    }

    fn the_mouse() -> Option<(i32, i32)> {
        let mut place = POINT::default();
        // SAFETY: `place` outlives the call, which writes one POINT.
        (unsafe { GetCursorPos(&mut place) } != 0).then_some((place.x, place.y))
    }

    /// As when the mouse jumps to Close from the bar's ground. The test does not move the mouse but the window.
    #[test]
    fn the_first_answer_is_for_the_place_where_the_mouse_is() {
        let Some((left, top)) = the_mouse() else {
            return skip("Windows gives this session no mouse");
        };
        let window = window(WS_POPUP);
        // Below the strip and in it.
        let on_close = || {
            [ON_CLOSE.1, 2].map(|below| {
                put_at(window, (left - ON_CLOSE.0, top - below));
                part_after_move(window, GROUND, (left, top))
            })
        };
        let by_gpui = on_close();
        assert!(complete(window));
        let completed = on_close();
        // The window is 2 pixels above the mouse now. The mouse is not at the place that is asked for.
        let beside = part_after_move(window, GROUND, (left - 10, top + 28));
        destroy(window);
        if the_mouse() != Some((left, top)) {
            return skip("the mouse was moved meanwhile");
        }
        assert_eq!(by_gpui, [HTCAPTION as isize, TOP]);
        assert_eq!(completed, [CLOSE, CLOSE]);
        assert_eq!(beside, HTCAPTION as isize);
    }

    fn put_at(window: HWND, (left, top): (i32, i32)) {
        let how = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: the window is this thread's, and with SWP_NOZORDER no other one is named.
        unsafe { SetWindowPos(window, null_mut(), left, top, 0, 0, how) };
    }

    /// The mouse is on Close. Each time GPUI has it on the bar's ground, so its answer shows whether it was told.
    #[test]
    fn a_question_without_a_move_behind_it_tells_of_none() {
        let Some(mouse) = the_mouse() else {
            return skip("Windows gives this session no mouse");
        };
        let window = window(WS_POPUP);
        assert!(complete(window));
        put_at(window, (mouse.0 - ON_CLOSE.0, mouse.1 - ON_CLOSE.1));
        let ahead_of_a_move = part_after_move(window, GROUND, mouse);
        let mut in_a_look = 0;
        MOUSE.with(|known| {
            known.look(|| {
                in_a_look = part_after_move(window, GROUND, mouse);
                true
            })
        });
        TOLD.set(GROUND.0);
        let by_another_thread = part_for_another_thread(window, mouse);
        destroy(window);
        if the_mouse() != Some(mouse) {
            return skip("the mouse was moved meanwhile");
        }
        let bar = HTCAPTION as isize;
        assert_eq!([ahead_of_a_move, in_a_look, by_another_thread], [CLOSE, bar, bar]);
    }

    /// What the window says of `asked`, a place of the screen, when another thread asks, as another program does.
    fn part_for_another_thread(window: HWND, asked: (i32, i32)) -> isize {
        // A window's handle is a number that any thread can use.
        let window = window as usize;
        let asker = thread::spawn(move || {
            let (place, mut answer) = (as_message(asked.0, asked.1), 0);
            // SAFETY: the message carries a place and no address. `answer` outlives the call, which writes one number
            // and does not wait for it longer than 10 s.
            let done = unsafe {
                SendMessageTimeoutW(window as HWND, WM_NCHITTEST, 0, place, SMTO_NORMAL, 10_000, &mut answer)
            };
            assert_ne!(done, 0, "{}", std::io::Error::last_os_error());
            answer as isize
        });
        while !asker.is_finished() {
            take_messages();
            thread::sleep(Duration::from_millis(5));
        }
        asker.join().expect("the window did not answer")
    }

    /// Takes all that waits for this thread's windows, as the loop of a program does.
    fn take_messages() {
        let mut message = MSG::default();
        // SAFETY: `message` outlives both calls. The first writes it, for any window of this thread, as the null says,
        // and the second only gets what the first has written.
        unsafe {
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
    }

    /// The cure of a late answer counts on this: the question that Windows itself asks ahead of a move does not come
    /// as another thread's. For that the window is shown under the mouse, which is put where it is already. Windows
    /// takes that as a move.
    #[test]
    fn windows_own_question_tells_of_the_mouse() {
        let Some(mouse) = the_mouse() else {
            return skip("Windows gives this session no mouse");
        };
        let window = window(WS_POPUP);
        assert!(complete(window));
        let how = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let (left, top) = (mouse.0 - ON_CLOSE.0, mouse.1 - ON_CLOSE.1);
        // SAFETY: the window is this thread's, and the value in place of another one puts it above all others.
        unsafe { SetWindowPos(window, HWND_TOPMOST, left, top, 0, 0, how) };
        TOLD.set(GROUND.0);
        ASKED.set(0);
        // SAFETY: the call takes two numbers.
        unsafe { SetCursorPos(mouse.0, mouse.1) };
        let limit = Instant::now() + Duration::from_secs(5);
        while TOLD.get() != ON_CLOSE.0 && Instant::now() < limit {
            take_messages();
            thread::sleep(Duration::from_millis(5));
        }
        let (told, asked) = (TOLD.get(), ASKED.get());
        destroy(window);
        if the_mouse() != Some(mouse) {
            return skip("the mouse was moved meanwhile");
        }
        if asked == 0 {
            return skip("Windows did not ask the window under the mouse");
        }
        assert_eq!(told, ON_CLOSE.0, "asked {asked} times");
    }

    /// The mouse is never over a window that is not shown. That GPUI does not hear of it while the mouse is still there
    /// is tested in `crate::top_bar`, and with the real mouse in the start test of the program.
    #[test]
    fn a_mouse_that_has_left_is_told_of() {
        let window = window(WS_OVERLAPPEDWINDOW);
        assert!(complete(window));
        for left in [WM_MOUSELEAVE, WM_NCMOUSELEAVE] {
            for moved in [WM_MOUSEMOVE, WM_NCMOUSEMOVE] {
                let before = LEFT.get();
                for message in [moved, left] {
                    // SAFETY: the window is this thread's, and neither message carries an address.
                    unsafe { SendMessageW(window, message, 0, 0) };
                }
                assert_eq!(LEFT.get(), before + 1, "{moved}, then {left}");
            }
        }
        destroy(window);
    }

    #[test]
    fn probe_what_windows_does_with_a_maximized_window() {
        use windows_sys::Win32::UI::WindowsAndMessaging as w;
        let gpui = w::WS_SYSMENU | w::WS_THICKFRAME | w::WS_MAXIMIZEBOX | w::WS_MINIMIZEBOX;
        for (name, style) in [
            ("test's, hidden", WS_OVERLAPPEDWINDOW | WS_MAXIMIZE),
            ("test's, shown", WS_OVERLAPPEDWINDOW | WS_MAXIMIZE | w::WS_VISIBLE),
            ("gpui's, hidden", gpui | WS_MAXIMIZE),
            ("gpui's, shown", gpui | WS_MAXIMIZE | w::WS_VISIBLE),
            ("popup, shown", WS_POPUP | WS_MAXIMIZE | w::WS_VISIBLE),
        ] {
            println!("PROBE {name}");
            let window = window(style);
            take_messages();
            let say = |when: &str| {
                let mut place = RECT::default();
                unsafe { GetWindowRect(window, &mut place) };
                let (zoomed, dpi) = unsafe { (IsZoomed(window), GetDpiForWindow(window)) };
                let style = unsafe { w::GetWindowLongW(window, w::GWL_STYLE) };
                println!("PROBE  {when}: {:?} work {:?} zoomed {zoomed} dpi {dpi} frame {} style {style:#x}",
                    edges(place), work_area(window), frame(dpi));
            };
            say("made");
            unsafe {
                let dpi = GetDpiForWindow(window) as usize;
                SendMessageW(window, WM_DPICHANGED, dpi << 16 | dpi, 0);
            }
            say("after the work area");
            for smaller in [0, 1, 40] {
                let [left, top, right, bottom] = work_area(window);
                let how = SWP_NOZORDER | SWP_NOACTIVATE;
                unsafe { SetWindowPos(window, null_mut(), left, top, right - left - smaller, bottom - top - smaller, how) };
                say(&format!("after the work area less {smaller}, no new frame"));
            }
            destroy(window);
        }
    }

    #[test]
    fn a_new_scale_leaves_a_window_that_fills_the_screen_where_windows_put_it() {
        let window = window(WS_OVERLAPPEDWINDOW | WS_MAXIMIZE);
        let place = || {
            let mut place = RECT::default();
            // SAFETY: `place` outlives the call, which writes one RECT.
            assert_ne!(unsafe { GetWindowRect(window, &mut place) }, 0, "{}", std::io::Error::last_os_error());
            edges(place)
        };
        let new_scale = || {
            // SAFETY: both calls are for a window of this thread. With the message goes the address of a RECT, but
            // neither `like_gpui` nor `procedure` reads it.
            unsafe {
                let dpi = GetDpiForWindow(window) as usize;
                SendMessageW(window, WM_DPICHANGED, dpi << 16 | dpi, 0);
            }
        };
        let by_windows = place();
        new_scale();
        assert_eq!(place(), work_area(window));
        assert!(complete(window));
        new_scale();
        assert_eq!(place(), by_windows);
        destroy(window);
    }
}
