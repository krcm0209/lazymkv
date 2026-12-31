//! The Windows `Tray` (the desktop app's design, parts 4, 6 and 10): a hidden window on a thread of its own, as
//! `WinDrives` has, owns the icon beside the clock, its menu and its messages. The texts' lengths, the picture inside
//! an .ico file, the taskbar's codes and what waits for the thread sit in `tray`, compiled and tested on every system.
//!
//! The app runs with raised rights and Explorer, which owns the taskbar, with ordinary ones, so Windows may drop what
//! Explorer sends here; `let_through` allows the five messages this window needs.

use std::cell::{Cell, RefCell};
use std::io;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use windows_sys::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_RESPECT_QUIET_TIME, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETFOCUS, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICONDATAW_0, NOTIFYICON_VERSION_4,
    NOTIFY_ICON_MESSAGE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, ChangeWindowMessageFilterEx, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW,
    DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, EndMenu, FindWindowW,
    GetForegroundWindow, GetMessageW, GetSystemMetrics, KillTimer, LoadIconW, PostMessageW, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem, SetTimer, TrackPopupMenuEx,
    UnregisterClassW, CW_USEDEFAULT, HICON, HMENU, IDI_APPLICATION, LR_DEFAULTCOLOR, MENU_ITEM_FLAGS, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW, SM_CXSMICON, SM_MENUDROPALIGNMENT, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_DESTROY, WM_NULL, WM_SETTINGCHANGE,
    WM_SYSCOLORCHANGE, WM_THEMECHANGED, WM_TIMER, WNDCLASSW,
};

use super::wide;
use crate::tray::{
    menu_event, menu_text, nul_ended, pick_icon, tray_anchor, tray_click, MessageTags, TrayClick, TrayGiven,
    MENU_CLOSE, MENU_OPEN,
};
use crate::{Tray, TrayEvent, TrayIcons, TrayMessage, TrayView, TrayWords};

/// The window class of every icon's window. A class belongs to the process, so the icons share it.
const CLASS: &str = "lazymkv-tray";
/// The title of an icon's window, which is never shown.
const TITLE: &str = "lazymkv tray";
/// The number of the icon on its window. The taskbar knows an icon by its window and this number, never by a GUID,
/// which Windows ties to the program's path.
const NUMBER: u32 = 1;

/// The message `WinTray`'s drop posts to end the window thread, in the class's own range, so a WM_CLOSE from another
/// process never removes the icon.
const STOP: u32 = WM_APP;
/// The message the taskbar sends for a click on the icon or on a message of it, and when a message comes on the screen.
const CLICK: u32 = WM_APP + 1;
/// The message `WinTray` posts when `TrayGiven` holds something new.
const GIVEN: u32 = WM_APP + 2;

/// The id of the timer that tries to add the icon again.
const RETRY: usize = 1;
/// The time between two tries to add the icon, in milliseconds.
const RETRY_EVERY: u32 = 2000;
/// The id of the timer that ends a wait after a change of Windows' settings.
const LOOK: usize = 2;
/// The time from a change of Windows' settings to its `LookChanged`, in milliseconds, so there is at most one in it.
const LOOK_EVERY: u32 = 200;

/// The version of the icon format, the one CreateIconFromResourceEx's description names for every picture.
const ICON_FORMAT: u32 = 0x0003_0000;

/// What tells the taskbar about the icon, true when it did as told: `notify`, or a stand-in in this module's tests,
/// since the real one neither refuses an icon when a test wants it to nor says what it was told.
type Taskbar = Box<dyn Fn(NOTIFY_ICON_MESSAGE, &NOTIFYICONDATAW) -> bool + Send>;

/// Held while an icon's thread registers the class and creates its window, and while it unregisters the class at its
/// end, so the class is never unregistered between another icon's registration and its window.
static CLASS_LOCK: Mutex<()> = Mutex::new(());

/// What the window procedure of this thread's window reaches. Everything that changes is in a cell of its own that is
/// read or set in one step, so nothing is borrowed while Windows, the taskbar or `events` runs: each of them can lead
/// back into the window procedure.
struct Icon {
    words: TrayWords,
    icons: TrayIcons,
    /// The caller's function, called on this thread.
    events: Box<dyn Fn(TrayEvent) + Send>,
    taskbar: Taskbar,
    /// The number of the message `TaskbarCreated`, which Explorer sends to every window once it has made its taskbar.
    taskbar_created: u32,
    /// What `WinTray`'s two calls left. Locked for a moment only, so those calls never wait for the taskbar.
    given: Arc<Mutex<TrayGiven>>,
    /// Whether the taskbar has the icon, as far as its last answer tells. Only the window thread changes it.
    in_taskbar: Arc<AtomicBool>,
    /// The tags of the messages the taskbar was given, of which `TrayEvent::MessageClicked` gives one back.
    tags: RefCell<MessageTags>,
    /// Whether the timer `LOOK` runs.
    look_waits: Cell<bool>,
    /// Whether the menu is open, so that the thread is inside the menu's own message loop.
    menu_open: Cell<bool>,
    /// Whether `STOP` came while the menu was open.
    stopping: Cell<bool>,
}

thread_local! {
    /// The icon of the window this thread owns: each icon's window lives on a thread of its own. From before the window
    /// is made until its WM_DESTROY.
    static ICON: RefCell<Option<Rc<Icon>>> = const { RefCell::new(None) };
}

/// The icon beside the clock (the desktop app's design, parts 4, 6 and 10). A thread of its own owns a hidden top-level
/// window, since a message-only window gets neither `TaskbarCreated` nor the changes of Windows' settings, which are
/// broadcasts. An icon that cannot be added, because the taskbar is not there yet or is busy, is tried again every two
/// seconds for as long as this value lives, and a taskbar that Explorer made anew gets the icon again. Dropping it
/// removes the icon and joins the thread, so it must not be dropped inside `events`, which runs on that thread.
/// Def: the desktop app's shell, task 3. Use: the same, task 9.
pub struct WinTray {
    /// What the window thread shows next.
    given: Arc<Mutex<TrayGiven>>,
    /// The window thread's own answer to `in_taskbar`.
    in_taskbar: Arc<AtomicBool>,
    /// The window (its HWND as a number, so the value can move to another thread), which drop stops with `STOP`.
    window: usize,
    /// The window thread, joined on drop.
    thread: Option<JoinHandle<()>>,
}

impl WinTray {
    /// Starts the window thread and returns once its window is there, before the icon is added: a taskbar that is busy
    /// or missing neither delays the start nor fails it. `view` is what the icon shows first. `events` is called on the
    /// icon's own thread and should return soon, since the icon answers nothing meanwhile. An .ico file in `icons` that
    /// cannot be read gives the icon Windows' own application picture. Err is Windows' error for the message's name,
    /// the window class or the window. Def: the desktop app's shell, task 3. Use: the same, task 9.
    pub fn new(
        words: TrayWords,
        icons: TrayIcons,
        view: TrayView,
        events: Box<dyn Fn(TrayEvent) + Send>,
    ) -> io::Result<WinTray> {
        WinTray::with_taskbar(words, icons, view, events, Box::new(notify))
    }

    /// `new`, with what tells the taskbar.
    fn with_taskbar(
        words: TrayWords,
        icons: TrayIcons,
        view: TrayView,
        events: Box<dyn Fn(TrayEvent) + Send>,
        taskbar: Taskbar,
    ) -> io::Result<WinTray> {
        let given = Arc::new(Mutex::new(TrayGiven::new(view)));
        let in_taskbar = Arc::new(AtomicBool::new(false));
        let icon = Icon {
            words,
            icons,
            events,
            taskbar,
            taskbar_created: taskbar_created()?,
            given: Arc::clone(&given),
            in_taskbar: Arc::clone(&in_taskbar),
            tags: RefCell::default(),
            look_waits: Cell::new(false),
            menu_open: Cell::new(false),
            stopping: Cell::new(false),
        };
        let (report, started) = mpsc::channel();
        let thread = std::thread::Builder::new().name("lazymkv-tray".into()).spawn(move || run(icon, report))?;
        match started.recv() {
            Ok(Ok(window)) => Ok(WinTray { given, in_taskbar, window, thread: Some(thread) }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err(io::Error::other("the icon's thread ended before its window was ready"))
            }
        }
    }

    /// Whether the taskbar has the icon, as far as its last answer tells: false until it took it, and again while an
    /// icon that it lost is tried anew. Def: the desktop app's shell, task 9. Use: the same, for the trial program.
    pub fn in_taskbar(&self) -> bool {
        self.in_taskbar.load(Ordering::SeqCst)
    }

    /// Tells the window thread that `given` holds something new.
    fn wake(&self) {
        // SAFETY: `window` is the window the thread created; PostMessageW only queues `GIVEN` for it, with no pointer
        // among its parameters, and fails when the window is already gone.
        unsafe { PostMessageW(self.window as HWND, GIVEN, 0, 0) };
    }
}

impl Tray for WinTray {
    fn show(&self, view: &TrayView) {
        lock(&self.given).show(view);
        self.wake();
    }

    fn message(&self, message: &TrayMessage) {
        lock(&self.given).give(message);
        self.wake();
    }
}

impl Drop for WinTray {
    fn drop(&mut self) {
        // SAFETY: `window` is the window the thread created; PostMessageW only queues `STOP` for it, with no pointer
        // among its parameters, and fails when the window is already gone.
        unsafe { PostMessageW(self.window as HWND, STOP, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The lock, taken through a poisoned state, so a panic elsewhere does not stop the icon.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The icon of this thread's window, None before the window is made and from its WM_DESTROY on. The slot itself is free
/// again when this returns.
fn icon() -> Option<Rc<Icon>> {
    ICON.try_with(|slot| slot.borrow().clone()).ok().flatten()
}

/// The number Windows gave the message `TaskbarCreated`; never 0, which is an error.
fn taskbar_created() -> io::Result<u32> {
    let name = wide("TaskbarCreated");
    // SAFETY: `name` is NUL-terminated and outlives the call, which only reads it.
    match unsafe { RegisterWindowMessageW(name.as_ptr()) } {
        0 => Err(io::Error::last_os_error()),
        number => Ok(number),
    }
}

/// Tells the taskbar `what` about the icon `data` names. False when there is no taskbar, when it did not answer in the
/// time Windows gives it, or when it refused; Windows does not say which.
fn notify(what: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
    // SAFETY: `data` is a whole NOTIFYICONDATAW with its own size in `cbSize`, whose texts end in a NUL (`nul_ended`),
    // and it outlives the call, which only reads it.
    unsafe { Shell_NotifyIconW(what, data) != 0 }
}

/// The description of `window`'s icon that only names it.
fn named(window: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: NUMBER,
        ..Default::default()
    }
}

/// The description of `window`'s icon that shows `view` with `picture`. `NIF_SHOWTIP` keeps Windows' own tooltip, which
/// `NOTIFYICON_VERSION_4` would leave to the program.
fn described(window: HWND, view: &TrayView, picture: &Picture) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: CLICK,
        hIcon: picture.handle,
        szTip: nul_ended(&view.tooltip),
        ..named(window)
    }
}

/// A picture for the icon. The taskbar copies it, so it lives for one call only.
struct Picture {
    handle: HICON,
    /// Whether `handle` was made for this value, which then destroys it; Windows' own picture is shared and stays.
    made: bool,
}

impl Picture {
    /// The picture of the .ico file `ico` in the size Windows wants beside the clock, asked anew each time (Ruling
    /// SH-E7), or Windows' own application picture when `ico` cannot be read.
    fn new(ico: &[u8]) -> Picture {
        let size = small_icon(taskbars_dpi());
        match pick_icon(ico, u32::try_from(size).unwrap_or(0)).and_then(|bytes| made_icon(bytes, size)) {
            Some(handle) => Picture { handle, made: true },
            None => {
                // SAFETY: a null module with IDI_APPLICATION, which is a number and no pointer to read, names a picture
                // of Windows itself.
                let handle = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
                Picture { handle, made: false }
            }
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        if self.made {
            // SAFETY: `handle` came from this value's CreateIconFromResourceEx, which did not share it, and is
            // destroyed once, here.
            unsafe { DestroyIcon(self.handle) };
        }
    }
}

/// How wide a small icon is on a screen with this scale. GetSystemMetrics does not follow a new scale in a program that
/// is aware of each screen's own.
fn small_icon(dpi: u32) -> i32 {
    // SAFETY: the call takes two numbers and gives one.
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }
}

/// The scale of the screen where the taskbar with the clock is, 96 for 100%. Without a taskbar it is the scale at the
/// sign-in. The icon is not shown then, and is made anew for the next taskbar.
fn taskbars_dpi() -> u32 {
    let class = wide("Shell_TrayWnd");
    // SAFETY: `class` is NUL-terminated and outlives the call. The null asks for a window with any title.
    let taskbar = unsafe { FindWindowW(class.as_ptr(), null()) };
    // SAFETY: the call reads a number of a window, and gives 0 for a null and for a window that is gone.
    match unsafe { GetDpiForWindow(taskbar) } {
        // SAFETY: the call takes nothing and gives a number.
        0 => unsafe { GetDpiForSystem() },
        dpi => dpi,
    }
}

/// An icon `size` points wide and high from `bytes`, one picture of an .ico file, as a bitmap or as a PNG. None when
/// Windows cannot read them. The caller destroys the icon.
fn made_icon(bytes: &[u8], size: i32) -> Option<HICON> {
    let length = u32::try_from(bytes.len()).ok()?;
    // Windows wants the bytes at an address that divides by four, which a place inside a file need not.
    let mut aligned = vec![0u32; bytes.len().div_ceil(4)];
    for (four, part) in aligned.iter_mut().zip(bytes.chunks(4)) {
        let mut whole = [0; 4];
        whole[..part.len()].copy_from_slice(part);
        *four = u32::from_ne_bytes(whole);
    }
    // SAFETY: `aligned` holds at least `length` bytes and outlives the call, which only reads them; the 1 asks for an
    // icon and not for a mouse pointer.
    let handle = unsafe {
        CreateIconFromResourceEx(aligned.as_ptr().cast(), length, 1, ICON_FORMAT, size, size, LR_DEFAULTCOLOR)
    };
    (!handle.is_null()).then_some(handle)
}

/// The icon's menu, destroyed with this value.
struct Menu(HMENU);

impl Menu {
    /// `lines` greyed, a separator when there are any, then the entry that opens the window, which is the default one
    /// and so bold, and the entry that closes the icon. None when Windows makes no menu.
    fn new(lines: &[String], words: &TrayWords) -> Option<Menu> {
        // SAFETY: CreatePopupMenu takes no argument.
        let handle = unsafe { CreatePopupMenu() };
        if handle.is_null() {
            return None;
        }
        let menu = Menu(handle);
        for line in lines {
            menu.add(MF_STRING | MF_GRAYED, 0, line);
        }
        if !lines.is_empty() {
            // SAFETY: the menu is this value's own; a separator has no text, so the null is not read.
            unsafe { AppendMenuW(menu.0, MF_SEPARATOR, 0, null()) };
        }
        menu.add(MF_STRING, MENU_OPEN, &words.open);
        menu.add(MF_STRING, MENU_CLOSE, &words.close);
        // SAFETY: the menu is this value's own; the 0 says that `MENU_OPEN` is an entry's id and not its place.
        unsafe { SetMenuDefaultItem(menu.0, MENU_OPEN, 0) };
        Some(menu)
    }

    /// Adds an entry at the end.
    fn add(&self, flags: MENU_ITEM_FLAGS, id: u32, text: &str) {
        let text = wide(menu_text(text));
        // SAFETY: the menu is this value's own; `text` is NUL-terminated and outlives the call, which copies it.
        unsafe { AppendMenuW(self.0, flags, id as usize, text.as_ptr()) };
    }

    /// Shows the menu at (`x`, `y`) and returns the id of the entry chosen, 0 for none, once it is closed. Meanwhile
    /// Windows hands this thread's messages to the window procedure from a loop of its own.
    fn ask(&self, window: HWND, (x, y): (i32, i32)) -> u32 {
        // SAFETY: GetSystemMetrics takes an index and returns a number.
        let to_the_left = unsafe { GetSystemMetrics(SM_MENUDROPALIGNMENT) } != 0;
        let side = if to_the_left { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
        // Without it the menu would stay open after a click elsewhere.
        // SAFETY: `window` is this thread's window.
        unsafe { SetForegroundWindow(window) };
        // SAFETY: the menu is this value's own and lives until after the call, and `window` is this thread's window;
        // the null says that no part of the screen is to stay free.
        let chosen = unsafe {
            TrackPopupMenuEx(self.0, side | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, x, y, window, null())
        };
        // Windows' own advice: without a message after it, the next menu can close as soon as it opens.
        // SAFETY: `window` is this thread's window; WM_NULL carries no pointer and does nothing.
        unsafe { PostMessageW(window, WM_NULL, 0, 0) };
        chosen as u32
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: the menu came from this value's CreatePopupMenu, belongs to no window, and is destroyed once, here.
        unsafe { DestroyMenu(self.0) };
    }
}

/// Adds the icon with the newest view, then shows the message that waited. A busy taskbar can add the icon and still
/// report a failure, so each try first removes what may be there; and a taskbar that did not take the version would
/// send codes with another meaning, so the icon then counts as not added.
fn add(window: HWND, icon: &Icon) {
    let view = lock(&icon.given).start_over();
    (icon.taskbar)(NIM_DELETE, &named(window));
    // Its messages went with the icon.
    icon.tags.borrow_mut().forget();
    let picture = Picture::new(icon.icons.of(view.icon));
    let version = NOTIFYICONDATAW {
        Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
        ..named(window)
    };
    let shown = described(window, &view, &picture);
    if !((icon.taskbar)(NIM_ADD, &shown) && (icon.taskbar)(NIM_SETVERSION, &version)) {
        return lost(window, icon);
    }
    icon.in_taskbar.store(true, Ordering::SeqCst);
    // SAFETY: `window` is this thread's window; the call only fails when the window has no such timer.
    unsafe { KillTimer(window, RETRY) };
    show_messages(window, icon);
}

/// Takes the icon for not being in the taskbar, and starts the timer that tries to add it. Should Windows refuse the
/// timer, the next `TaskbarCreated` still adds the icon.
fn lost(window: HWND, icon: &Icon) {
    icon.in_taskbar.store(false, Ordering::SeqCst);
    // SAFETY: `window` is this thread's window; with no timer procedure, the timer posts WM_TIMER to it.
    unsafe { SetTimer(window, RETRY, RETRY_EVERY, None) };
}

/// Shows what `WinTray`'s calls left. While the taskbar does not have the icon, it all waits for `add`.
fn given(window: HWND, icon: &Icon) {
    if !icon.in_taskbar.load(Ordering::SeqCst) {
        return;
    }
    let changed = lock(&icon.given).take_view();
    if let Some(view) = changed {
        let picture = Picture::new(icon.icons.of(view.icon));
        if !(icon.taskbar)(NIM_MODIFY, &described(window, &view, &picture)) {
            return lost(window, icon);
        }
    }
    show_messages(window, icon);
}

/// Shows every message that waits, oldest first. The first refusal of a message can mean that the icon is gone, so the
/// icon is added again and the message with it; after the second one the message is dropped and the icon stays.
fn show_messages(window: HWND, icon: &Icon) {
    loop {
        // A statement of its own, so the lock is free again while the taskbar is told.
        let next = lock(&icon.given).next_message();
        let Some(waiting) = next else {
            return;
        };
        let data = NOTIFYICONDATAW {
            uFlags: NIF_INFO | NIF_SHOWTIP,
            szInfo: nul_ended(&waiting.message.text),
            szInfoTitle: nul_ended(&waiting.message.title),
            dwInfoFlags: NIIF_RESPECT_QUIET_TIME,
            ..named(window)
        };
        // Before the call, during which the taskbar can say already that the message came on.
        icon.tags.borrow_mut().given(&waiting.message.tag, Instant::now());
        if (icon.taskbar)(NIM_MODIFY, &data) {
            continue;
        }
        // The icon was taken out of the taskbar with all its messages, now or just before this second try.
        icon.tags.borrow_mut().forget();
        let waits = lock(&icon.given).give_back(waiting);
        if waits {
            return lost(window, icon);
        }
    }
}

/// Answers a `CLICK`: the low half of `lparam` is the taskbar's code, and `wparam` the place on the screen.
fn clicked(window: HWND, icon: &Icon, wparam: WPARAM, lparam: LPARAM) {
    match tray_click((lparam & 0xFFFF) as u32) {
        TrayClick::Open => (icon.events)(TrayEvent::Open),
        TrayClick::Menu => open_menu(window, icon, wparam),
        TrayClick::Message => {
            let tag = icon.tags.borrow().clicked(Instant::now());
            if let Some(tag) = tag {
                (icon.events)(TrayEvent::MessageClicked(tag));
            }
        }
        TrayClick::MessageShown => icon.tags.borrow_mut().came_on(Instant::now()),
        TrayClick::Nothing => {}
    }
}

/// Shows the menu and reports what was chosen. A second request while it is open changes nothing. When `STOP` came
/// meanwhile, this destroys the window, since `STOP` itself was handled inside the menu's loop. After Esc the keyboard
/// goes back to the taskbar, where a user without a mouse came from.
fn open_menu(window: HWND, icon: &Icon, wparam: WPARAM) {
    if icon.menu_open.replace(true) {
        return;
    }
    let lines = lock(&icon.given).lines();
    let chosen = Menu::new(&lines, &icon.words).map_or(0, |menu| menu.ask(window, tray_anchor(wparam)));
    icon.menu_open.set(false);
    if icon.stopping.get() {
        // SAFETY: `window` is this thread's window, which `STOP` left for this call.
        unsafe { DestroyWindow(window) };
        return;
    }
    match menu_event(chosen) {
        Some(event) => (icon.events)(event),
        None => {
            // After a click elsewhere the window clicked is in front, and the keyboard stays there.
            // SAFETY: GetForegroundWindow takes no argument.
            if unsafe { GetForegroundWindow() } == window {
                (icon.taskbar)(NIM_SETFOCUS, &named(window));
            }
        }
    }
}

/// Notes a change of Windows' settings. One switch of the theme brings a row of these messages, so `LookChanged` goes
/// out once, when the timer ends; a change after that starts the next wait, so none is missed.
fn look_changed(window: HWND, icon: &Icon) {
    if icon.look_waits.replace(true) {
        return;
    }
    // SAFETY: `window` is this thread's window; with no timer procedure, the timer posts WM_TIMER to it.
    if unsafe { SetTimer(window, LOOK, LOOK_EVERY, None) } == 0 {
        // No timer: better at once than never.
        look_settled(window, icon);
    }
}

/// Ends the wait `look_changed` started and reports the change.
fn look_settled(window: HWND, icon: &Icon) {
    // SAFETY: `window` is this thread's window; the call only fails when the window has no such timer.
    unsafe { KillTimer(window, LOOK) };
    if icon.look_waits.replace(false) {
        (icon.events)(TrayEvent::LookChanged);
    }
}

/// The window procedure of every icon's window: the taskbar's clicks and its `TaskbarCreated`, the changes of
/// Windows' settings, the two timers, and `WinTray`'s own `GIVEN` and `STOP`. WM_CLOSE is ignored, as in `WinDrives`,
/// and WM_DESTROY removes the icon and ends the message loop. Every other message, WM_QUERYENDSESSION and
/// WM_ENDSESSION among them, gets Windows' default, which lets the session end.
///
/// # Safety
///
/// Only Windows calls it, for a window of the class on this thread, with the message's own parameters.
unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let Some(icon) = icon() else {
        // SAFETY: Windows' default handling, with the parameters Windows passed for `window`, unchanged.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    };
    match message {
        CLICK => clicked(window, &icon, wparam, lparam),
        GIVEN => given(window, &icon),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => look_changed(window, &icon),
        WM_TIMER if wparam == LOOK => look_settled(window, &icon),
        WM_TIMER if wparam == RETRY => {
            // A tick can still be on its way when the icon was added meanwhile.
            if !icon.in_taskbar.load(Ordering::SeqCst) {
                add(window, &icon);
            }
        }
        STOP if icon.menu_open.get() => {
            // This runs inside the menu's own loop, which has to end first; `open_menu` then destroys the window.
            icon.stopping.set(true);
            // SAFETY: EndMenu takes no argument and closes this thread's menu.
            unsafe { EndMenu() };
        }
        STOP => {
            // SAFETY: `window` is this thread's window, which the message is for.
            unsafe { DestroyWindow(window) };
        }
        // Ignored: only another process sends it, and the icon lives as long as the app.
        WM_CLOSE => {}
        WM_DESTROY => {
            // First, so that a `TaskbarCreated` during the next call does not add the icon again.
            drop(ICON.take());
            (icon.taskbar)(NIM_DELETE, &named(window));
            for timer in [RETRY, LOOK] {
                // SAFETY: `window` is this thread's window, still valid during WM_DESTROY; the call only fails when
                // the window has no such timer.
                unsafe { KillTimer(window, timer) };
            }
            // SAFETY: PostQuitMessage takes an exit code and posts WM_QUIT to this thread's queue.
            unsafe { PostQuitMessage(0) };
        }
        _ if message == icon.taskbar_created => add(window, &icon),
        // SAFETY: Windows' default handling, with the parameters Windows passed for `window`, unchanged.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

/// The window thread: the class, the window and its message filter, then the first try to add the icon, then the
/// message loop until WM_QUIT. `report` gets the window, before that first try, or Windows' error for the class or the
/// window, after which the thread ends. At the end the class is unregistered, which Windows refuses while another
/// icon's window uses it.
fn run(icon: Icon, report: mpsc::Sender<io::Result<usize>>) {
    let icon = Rc::new(icon);
    ICON.set(Some(Rc::clone(&icon)));
    // SAFETY: a null name asks for the running program's own module, whose handle is not released.
    let module = unsafe { GetModuleHandleW(null()) };
    let class = wide(CLASS);
    match open_window(module, &class) {
        Ok(window) => {
            let_through(window, icon.taskbar_created);
            let _ = report.send(Ok(window as usize));
            add(window, &icon);
            pump(window);
        }
        Err(error) => {
            drop(ICON.take());
            let _ = report.send(Err(error));
        }
    }
    let _class = lock(&CLASS_LOCK);
    // SAFETY: `class` is NUL-terminated and outlives the call, which only reads it; Windows refuses the call while a
    // window of the class still lives.
    unsafe { UnregisterClassW(class.as_ptr(), module) };
}

/// Registers the class, which another icon may have registered already (`ERROR_CLASS_ALREADY_EXISTS` counts as
/// registered), and creates this thread's top-level window, never shown, both under `CLASS_LOCK`.
fn open_window(module: HINSTANCE, class: &[u16]) -> io::Result<HWND> {
    let _class = lock(&CLASS_LOCK);
    let description = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(procedure),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: module,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
    };
    // SAFETY: `description` and the class name it points at outlive the call, which copies them; the procedure is a
    // function of the program, alive as long as the class.
    if unsafe { RegisterClassW(&description) } == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS as i32) {
            return Err(error);
        }
    }
    let title = wide(TITLE);
    // SAFETY: the class and the title are NUL-terminated and outlive the call, which only reads them; the parent, the
    // menu and the creation data are null, which a top-level window accepts.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            0,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    };
    if window.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(window)
    }
}

/// Lets five messages from programs with lesser rights reach `window`, and no other window of the app:
/// `TaskbarCreated`, the taskbar's clicks, and the three that tell of a change of Windows' settings. `STOP` and
/// `GIVEN` are not among them. A refusal is no error: the icon is still added, and without raised rights nothing is
/// held back.
fn let_through(window: HWND, taskbar_created: u32) {
    for message in [taskbar_created, CLICK, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED] {
        // SAFETY: `window` is this thread's window, and a null pointer says that no report is wanted.
        unsafe { ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, null_mut()) };
    }
}

/// Dispatches this thread's messages until WM_QUIT. When GetMessageW fails instead, the window is destroyed, so its
/// WM_DESTROY still removes the icon.
fn pump(window: HWND) {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is a local the call writes; a null window takes every message of this thread.
        let got = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if got == 0 {
            return;
        }
        if got < 0 {
            // SAFETY: `window` is the window this thread created; when it is already gone the call fails and does
            // nothing, since a thread cannot destroy another thread's window.
            unsafe { DestroyWindow(window) };
            return;
        }
        // SAFETY: `message` is the message GetMessageW just wrote.
        unsafe { DispatchMessageW(&message) };
    }
}

/// Most tests give the icon a stand-in for the taskbar, which records what it is told and answers as the test wants.
/// The real one does neither. Each icon has its own, since the tests run side by side in one process.
#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::time::Duration;

    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetGuiResources, GET_GUI_RESOURCES_FLAGS, GR_GDIOBJECTS, GR_USEROBJECTS,
    };
    use windows_sys::Win32::UI::Shell::{NINF_KEY, NIN_BALLOONSHOW, NIN_BALLOONUSERCLICK, NIN_SELECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetGUIThreadInfo, GetMenuDefaultItem, GetMenuItemCount, GetMenuItemID, GetMenuState, GetMenuStringW,
        GetWindowThreadProcessId, IsWindow, SendMessageW, GUITHREADINFO, GUI_INMENUMODE, MF_BYPOSITION, WM_CONTEXTMENU,
        WM_MOUSEMOVE,
    };

    use super::*;
    use crate::testutil::{ci_factor, ico, skip, within};
    use crate::win::until_nul;
    use crate::TrayIcon;

    /// The longest wait for something that must happen.
    fn limit() -> Duration {
        Duration::from_secs(5) * ci_factor()
    }

    /// A wait in which an icon that counts as lost would be tried again.
    const PAST_A_RETRY: Duration = Duration::from_millis(RETRY_EVERY as u64 + 500);

    /// One thing the taskbar was told.
    #[derive(Debug, PartialEq)]
    struct Told {
        what: NOTIFY_ICON_MESSAGE,
        flags: u32,
        tip: String,
        title: String,
        text: String,
    }

    impl Told {
        fn new(what: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> Told {
            assert_eq!((data.cbSize as usize, data.uID), (size_of::<NOTIFYICONDATAW>(), NUMBER));
            let text = |units: &[u16]| String::from_utf16_lossy(until_nul(units));
            Told {
                what,
                flags: data.uFlags,
                tip: text(&data.szTip),
                title: text(&data.szInfoTitle),
                text: text(&data.szInfo),
            }
        }
    }

    /// A taskbar that answers with `answer`, and all it is told.
    fn taskbar(answer: impl Fn(&Told) -> bool + Send + 'static) -> (Taskbar, Receiver<Told>) {
        let (sender, all) = mpsc::channel();
        let taskbar: Taskbar = Box::new(move |what, data| {
            let told = Told::new(what, data);
            // The answer first, so a test that has read what was told can no longer change it.
            let answered = answer(&told);
            let _ = sender.send(told);
            answered
        });
        (taskbar, all)
    }

    /// The caller's function, and all it is called with that is `wanted`.
    fn events(wanted: fn(&TrayEvent) -> bool) -> (Box<dyn Fn(TrayEvent) + Send>, Receiver<TrayEvent>) {
        let (sender, heard) = mpsc::channel();
        let events = move |event: TrayEvent| {
            if wanted(&event) {
                let _ = sender.send(event);
            }
        };
        (Box::new(events), heard)
    }

    /// One picture as an .ico file holds it: 16 points wide and high, 32 bits for each, all white.
    fn bitmap() -> Vec<u8> {
        let mut bytes = Vec::new();
        // BITMAPINFOHEADER: its size, the width, twice the height (the picture and its mask), one plane and 32 bits,
        // then six numbers that may be 0.
        for number in [40u32, 16, 32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            bytes.extend(number.to_le_bytes());
        }
        bytes.extend([0xFF; 16 * 16 * 4]);
        // The mask: 16 rows of 16 bits, each filled up to four bytes; 0 shows the point.
        bytes.extend([0; 16 * 4]);
        bytes
    }

    fn icons() -> TrayIcons {
        let ico: &'static [u8] = Box::leak(ico(&[(16, &bitmap())]).into_boxed_slice());
        TrayIcons { ready: ico, working: ico, needs_you: ico, cannot_work: ico }
    }

    fn words() -> TrayWords {
        TrayWords { open: "open".into(), close: "close".into() }
    }

    fn view(tooltip: &str) -> TrayView {
        TrayView { icon: TrayIcon::Working, tooltip: tooltip.into(), lines: vec!["a line".into()] }
    }

    fn message(tag: &str) -> TrayMessage {
        TrayMessage { title: "a title".into(), text: format!("the text of {tag}"), tag: tag.into() }
    }

    /// An icon whose taskbar answers with `answer`, with all the taskbar is told and all the caller hears but
    /// `LookChanged`: every window on the machine hears of a change of its settings, at any moment of a test.
    fn icon_with(
        answer: impl Fn(&Told) -> bool + Send + 'static,
    ) -> (WinTray, Receiver<Told>, Receiver<TrayEvent>) {
        icon_hearing(|event| *event != TrayEvent::LookChanged, answer)
    }

    /// `icon_with`, but the caller hears what is `wanted`.
    fn icon_hearing(
        wanted: fn(&TrayEvent) -> bool,
        answer: impl Fn(&Told) -> bool + Send + 'static,
    ) -> (WinTray, Receiver<Told>, Receiver<TrayEvent>) {
        let (taskbar, told) = taskbar(answer);
        let (events, heard) = events(wanted);
        let tray = WinTray::with_taskbar(words(), icons(), view("first"), events, taskbar).expect("the icon starts");
        (tray, told, heard)
    }

    /// The next thing the taskbar is told.
    fn next(told: &Receiver<Told>) -> Told {
        told.recv_timeout(limit()).expect("the taskbar is told something")
    }

    /// Reads the three things a taskbar that takes the icon is told, and checks them.
    fn expect_added(told: &Receiver<Told>, tip: &str) {
        assert_eq!(next(told).what, NIM_DELETE);
        let added = next(told);
        assert_eq!((added.what, added.flags), (NIM_ADD, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP));
        assert_eq!(added.tip, tip);
        assert_eq!(next(told).what, NIM_SETVERSION);
    }

    fn post(tray: &WinTray, message: u32, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: `window` is the icon's window; the call only queues the message, which carries no pointer.
        let posted = unsafe { PostMessageW(tray.window as HWND, message, wparam, lparam) };
        assert_ne!(posted, 0, "the message was not posted");
    }

    /// Sends `message` and returns once the window thread has handled it.
    fn send(tray: &WinTray, message: u32) {
        // SAFETY: `window` is the icon's window; the message's parameters are 0, so it carries no pointer.
        unsafe { SendMessageW(tray.window as HWND, message, 0, 0) };
    }

    /// Posts `code` as the taskbar does: the code in the low half, the icon's number in the high one.
    fn post_click(tray: &WinTray, code: u32) {
        post(tray, CLICK, 0, (NUMBER << 16 | code) as LPARAM);
    }

    /// Fails when the drop has not ended the window thread in time, instead of hanging the test.
    fn drop_in_time(tray: WinTray) {
        within(limit(), move || drop(tray));
    }

    /// The real taskbar, or its absence, on the machine the test runs on. Two at once also prove that the window class
    /// is shared.
    #[test]
    fn new_returns_and_a_drop_ends_the_thread_with_or_without_a_taskbar() {
        let start = || {
            let (events, _) = events(|_| true);
            within(limit(), move || WinTray::new(words(), icons(), view("first"), events)).expect("the icon starts")
        };
        let (first, second) = (start(), start());
        first.show(&view("second"));
        first.message(&message("a"));
        drop_in_time(first);
        drop_in_time(second);
    }

    #[test]
    fn an_icon_the_taskbar_refuses_is_tried_again_every_two_seconds() {
        let started = Instant::now();
        let (tray, told, _heard) = icon_with(|_| false);
        for _ in 0..3 {
            assert_eq!(next(&told).what, NIM_DELETE, "a try starts by removing what may be there");
            assert_eq!(next(&told).what, NIM_ADD);
        }
        // Two waits lie between three tries. The lower bound leaves room for a coarse clock.
        assert!(started.elapsed() > Duration::from_secs(3), "three tries within {:?}", started.elapsed());
        drop_in_time(tray);
    }

    /// The answer is given a moment after the taskbar has the icon, hence the wait.
    #[test]
    fn the_icon_says_whether_the_taskbar_has_it() {
        let there = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&there);
        let (tray, told, _heard) = icon_with(move |_| seen.load(Ordering::SeqCst));
        assert_eq!([next(&told).what, next(&told).what], [NIM_DELETE, NIM_ADD], "the first try, which is refused");
        assert!(!tray.in_taskbar());
        there.store(true, Ordering::SeqCst);
        let started = Instant::now();
        while !tray.in_taskbar() {
            assert!(started.elapsed() < limit(), "the taskbar took the icon, and nothing says so");
            std::thread::sleep(Duration::from_millis(20));
        }
        drop_in_time(tray);
    }

    #[test]
    fn an_added_icon_is_not_tried_again() {
        let (tray, told, _heard) = icon_with(|_| true);
        expect_added(&told, "first");
        assert_eq!(told.recv_timeout(PAST_A_RETRY), Err(RecvTimeoutError::Timeout));
        drop_in_time(tray);
        assert_eq!(told.try_iter().map(|told| told.what).collect::<Vec<_>>(), vec![NIM_DELETE], "the drop removes it");
    }

    #[test]
    fn a_taskbar_made_anew_gets_the_icon_again() {
        let (tray, told, _heard) = icon_with(|_| true);
        expect_added(&told, "first");
        post(&tray, taskbar_created().expect("the message has a number"), 0, 0);
        expect_added(&told, "first");
        drop_in_time(tray);
    }

    #[test]
    fn a_new_view_and_a_message_reach_the_taskbar_cut_to_its_lengths() {
        let (tray, told, _heard) = icon_with(|_| true);
        expect_added(&told, "first");
        tray.show(&view(&"v".repeat(200)));
        let changed = next(&told);
        assert_eq!((changed.what, changed.flags), (NIM_MODIFY, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP));
        assert_eq!(changed.tip, format!("{}…", "v".repeat(126)));
        tray.message(&TrayMessage { title: "t".repeat(100), text: "x".repeat(300), tag: "a".into() });
        let shown = next(&told);
        assert_eq!((shown.what, shown.flags), (NIM_MODIFY, NIF_INFO | NIF_SHOWTIP));
        assert_eq!(shown.title, format!("{}…", "t".repeat(62)));
        assert_eq!(shown.text, format!("{}…", "x".repeat(254)));
        drop_in_time(tray);
    }

    /// SH-E6, and the tag of the message that was shown comes back.
    #[test]
    fn the_last_message_waits_for_the_icon_and_a_click_gives_its_tag() {
        let there = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&there);
        let (tray, told, heard) = icon_with(move |_| seen.load(Ordering::SeqCst));
        assert_eq!([next(&told).what, next(&told).what], [NIM_DELETE, NIM_ADD], "the first try, which is refused");
        tray.message(&message("a"));
        tray.message(&message("b"));
        there.store(true, Ordering::SeqCst);
        let shown = std::iter::repeat_with(|| next(&told)).find(|told| told.flags & NIF_INFO != 0).unwrap();
        assert_eq!((shown.title.as_str(), shown.text.as_str()), ("a title", "the text of b"));
        post_click(&tray, NIN_BALLOONUSERCLICK);
        assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::MessageClicked("b".into())));
        assert!(told.try_iter().all(|told| told.flags & NIF_INFO == 0), "another message was shown");
        drop_in_time(tray);
    }

    /// SP-R28: Windows took both, and shows one after the other.
    #[test]
    fn a_click_means_the_message_on_the_screen() {
        let (tray, told, heard) = icon_with(|_| true);
        expect_added(&told, "first");
        for tag in ["a", "b"] {
            tray.message(&message(tag));
            assert_eq!(next(&told).text, message(tag).text);
        }
        for tag in ["a", "b"] {
            post_click(&tray, NIN_BALLOONSHOW);
            post_click(&tray, NIN_BALLOONUSERCLICK);
            assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::MessageClicked(tag.into())));
        }
        drop_in_time(tray);
    }

    #[test]
    fn without_a_word_from_windows_the_last_one_counts() {
        let (tray, told, heard) = icon_with(|_| true);
        expect_added(&told, "first");
        for tag in ["a", "b"] {
            tray.message(&message(tag));
            assert_eq!(next(&told).text, message(tag).text);
        }
        post_click(&tray, NIN_BALLOONUSERCLICK);
        assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::MessageClicked("b".into())));
        drop_in_time(tray);
    }

    /// The first message was taken and never shown, and Explorer has made its taskbar anew since.
    #[test]
    fn a_message_of_the_taskbar_before_is_not_meant_any_more() {
        let (tray, told, heard) = icon_with(|_| true);
        expect_added(&told, "first");
        tray.message(&message("a"));
        assert_eq!(next(&told).text, message("a").text);
        post(&tray, taskbar_created().expect("the message has a number"), 0, 0);
        expect_added(&told, "first");
        tray.message(&message("b"));
        assert_eq!(next(&told).text, message("b").text);
        post_click(&tray, NIN_BALLOONSHOW);
        post_click(&tray, NIN_BALLOONUSERCLICK);
        assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::MessageClicked("b".into())));
        drop_in_time(tray);
    }

    /// A message that is refused twice is never shown, so its tag must not stand before the next one's.
    #[test]
    fn a_message_the_taskbar_refused_is_never_meant() {
        let (tray, told, heard) = icon_with(|told| told.text != message("a").text);
        expect_added(&told, "first");
        tray.message(&message("a"));
        assert_eq!(next(&told).text, message("a").text, "the first try");
        expect_added(&told, "first");
        assert_eq!(next(&told).text, message("a").text, "the second try");
        tray.message(&message("b"));
        assert_eq!(next(&told).text, message("b").text);
        post_click(&tray, NIN_BALLOONSHOW);
        post_click(&tray, NIN_BALLOONUSERCLICK);
        assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::MessageClicked("b".into())));
        drop_in_time(tray);
    }

    #[test]
    fn a_message_the_taskbar_refuses_is_shown_once_the_icon_is_added_again() {
        let refused = AtomicBool::new(false);
        let (tray, told, _heard) =
            icon_with(move |told| told.what != NIM_MODIFY || refused.swap(true, Ordering::SeqCst));
        expect_added(&told, "first");
        tray.message(&message("a"));
        assert_eq!(next(&told).text, "the text of a");
        expect_added(&told, "first");
        assert_eq!(next(&told).text, "the text of a");
        drop_in_time(tray);
    }

    /// Such a message costs the icon one removal and is then dropped, and the next one gets its own two tries.
    #[test]
    fn a_message_the_taskbar_always_refuses_leaves_the_icon_in_peace() {
        let (tray, told, _heard) = icon_with(|told| told.flags & NIF_INFO == 0);
        expect_added(&told, "first");
        for tag in ["a", "b"] {
            tray.message(&message(tag));
            let text = message(tag).text;
            assert_eq!(next(&told).text, text, "the first try");
            expect_added(&told, "first");
            assert_eq!(next(&told).text, text, "the second try");
            assert_eq!(told.recv_timeout(PAST_A_RETRY), Err(RecvTimeoutError::Timeout), "the icon stays");
        }
        drop_in_time(tray);
    }

    #[test]
    fn a_click_on_the_icon_opens_and_a_move_of_the_mouse_does_nothing() {
        let (tray, _told, heard) = icon_with(|_| true);
        post_click(&tray, WM_MOUSEMOVE);
        // No message was shown, so there is no tag to give back.
        post_click(&tray, NIN_BALLOONUSERCLICK);
        post_click(&tray, NIN_SELECT);
        assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::Open));
        post_click(&tray, NIN_SELECT | NINF_KEY);
        assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::Open));
        drop_in_time(tray);
        assert_eq!(heard.try_iter().count(), 0);
    }

    /// `tray` names the codes by their numbers, so every system can test them; here Windows' own names are compared.
    #[test]
    fn the_codes_are_those_of_windows() {
        assert_eq!(tray_click(NIN_SELECT), TrayClick::Open);
        assert_eq!(tray_click(NIN_SELECT | NINF_KEY), TrayClick::Open);
        assert_eq!(tray_click(WM_CONTEXTMENU), TrayClick::Menu);
        assert_eq!(tray_click(NIN_BALLOONUSERCLICK), TrayClick::Message);
        assert_eq!(tray_click(NIN_BALLOONSHOW), TrayClick::MessageShown);
        assert_eq!(tray_click(WM_MOUSEMOVE), TrayClick::Nothing);
    }

    /// The messages are sent, as Windows does: it refuses to post a WM_SETTINGCHANGE.
    #[test]
    fn two_changes_of_the_settings_at_once_are_one_event() {
        let (tray, _told, heard) = icon_hearing(|_| true, |_| true);
        // On a machine that paused between the two they were not at once, and the test tries again.
        for _ in 0..10 {
            let start = Instant::now();
            send(&tray, WM_SETTINGCHANGE);
            send(&tray, WM_THEMECHANGED);
            let at_once = start.elapsed() < Duration::from_millis(u64::from(LOOK_EVERY) / 2);
            assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::LookChanged));
            let second = heard.recv_timeout(Duration::from_millis(u64::from(LOOK_EVERY) * 3));
            if at_once {
                assert_eq!(second, Err(RecvTimeoutError::Timeout), "a second event for the same change");
                // A change after that is an event again.
                send(&tray, WM_SYSCOLORCHANGE);
                assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::LookChanged));
                return drop_in_time(tray);
            }
        }
        panic!("the machine paused between two messages ten times in a row");
    }

    #[test]
    fn an_outside_wm_close_leaves_the_icon() {
        let (tray, _told, heard) = icon_with(|_| true);
        send(&tray, WM_CLOSE);
        // SAFETY: IsWindow only reads whether the handle names a window.
        assert_ne!(unsafe { IsWindow(tray.window as HWND) }, 0, "an outside WM_CLOSE destroyed the window");
        post_click(&tray, NIN_SELECT);
        assert_eq!(heard.recv_timeout(limit()), Ok(TrayEvent::Open), "the thread still answers");
        drop_in_time(tray);
    }

    /// Waits until `tray`'s thread is inside the loop of an open menu. False when it is not after five seconds, as on a
    /// machine where Windows shows no menu.
    fn menu_opens(tray: &WinTray) -> bool {
        // SAFETY: the window lives as long as `tray`; the null says that the process's id is not wanted.
        let thread = unsafe { GetWindowThreadProcessId(tray.window as HWND, null_mut()) };
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            let mut state = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            // SAFETY: `state` has its own size in `cbSize` and outlives the call, which writes at most that much to it.
            let read = unsafe { GetGUIThreadInfo(thread, &mut state) };
            if read != 0 && state.flags & GUI_INMENUMODE != 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// The menu has a message loop of its own, which nobody at a test machine ends with a click.
    #[test]
    fn a_drop_ends_the_thread_while_the_menu_is_open() {
        let (tray, told, heard) = icon_with(|_| true);
        expect_added(&told, "first");
        post_click(&tray, WM_CONTEXTMENU);
        if !menu_opens(&tray) {
            drop_in_time(tray);
            return skip("Windows shows no menu here, so a drop while one is open is not checked");
        }
        drop_in_time(tray);
        assert_eq!(told.try_iter().map(|told| told.what).collect::<Vec<_>>(), vec![NIM_DELETE]);
        assert_eq!(heard.try_iter().count(), 0, "nothing was chosen");
    }

    #[test]
    fn the_menu_has_the_plain_lines_then_open_as_the_default_then_close() {
        let menu = Menu::new(&["Salt & Pepper".into(), "5 minutes left".into()], &words()).expect("a menu");
        let text = |place: u32| {
            let mut units = [0u16; 64];
            // SAFETY: the menu lives; `units` holds the 64 units the call may write, with the NUL that ends them.
            unsafe { GetMenuStringW(menu.0, place, units.as_mut_ptr(), units.len() as i32, MF_BYPOSITION) };
            String::from_utf16_lossy(until_nul(&units))
        };
        // SAFETY: the menu lives; the call reads one entry's flags.
        let state = |place: u32| unsafe { GetMenuState(menu.0, place, MF_BYPOSITION) };
        // SAFETY: the menu lives; the call counts its entries.
        assert_eq!(unsafe { GetMenuItemCount(menu.0) }, 5);
        assert_eq!([text(0), text(1), text(3), text(4)], ["Salt && Pepper", "5 minutes left", "open", "close"]);
        assert_eq!([0, 1, 3, 4].map(|place| state(place) & MF_GRAYED), [MF_GRAYED, MF_GRAYED, 0, 0]);
        assert_eq!(state(2) & MF_SEPARATOR, MF_SEPARATOR);
        // SAFETY: the menu lives; the calls read two entries' ids and the default one's.
        let ids = unsafe { [GetMenuItemID(menu.0, 3), GetMenuItemID(menu.0, 4), GetMenuDefaultItem(menu.0, 0, 0)] };
        assert_eq!(ids, [MENU_OPEN, MENU_CLOSE, MENU_OPEN]);
    }

    #[test]
    fn the_icon_has_the_size_for_the_scale_of_the_taskbars_screen() {
        assert_eq!([96, 144, 192].map(small_icon), [16, 24, 32]);
        assert!(taskbars_dpi() >= 96);
    }

    #[test]
    fn a_menu_without_plain_lines_starts_with_open() {
        let menu = Menu::new(&[], &words()).expect("a menu");
        // SAFETY: the menu lives; the calls count its entries and read the first one's id.
        assert_eq!(unsafe { (GetMenuItemCount(menu.0), GetMenuItemID(menu.0, 0)) }, (2, MENU_OPEN));
    }

    #[test]
    fn an_ico_that_cannot_be_read_gives_windows_own_picture() {
        assert!(Picture::new(&ico(&[(16, &bitmap())])).made);
        let picture = Picture::new(b"no picture at all");
        assert!(!picture.made);
        assert!(!picture.handle.is_null());
    }

    /// A thousand changes of the view make a thousand pictures, and each opening of the menu one menu. Windows gives a
    /// program at most 10000 of either kind of handle. The tests beside this one hold a few, hence the wide bounds.
    #[test]
    fn a_thousand_pictures_and_menus_leave_no_handle_behind() {
        let held = |kind: GET_GUI_RESOURCES_FLAGS| {
            // SAFETY: GetCurrentProcess's handle needs no closing, and the call returns a count.
            i64::from(unsafe { GetGuiResources(GetCurrentProcess(), kind) })
        };
        let ico = ico(&[(16, &bitmap())]);
        let (user, gdi) = (held(GR_USEROBJECTS), held(GR_GDIOBJECTS));
        let pictures: Vec<Picture> = (0..1000).map(|_| Picture::new(&ico)).collect();
        assert!(held(GR_USEROBJECTS) - user > 500, "the count does not see the pictures, so it proves nothing");
        drop(pictures);
        for _ in 0..1000 {
            drop(Menu::new(&["a line".into()], &words()).expect("a menu"));
        }
        assert!(held(GR_USEROBJECTS) - user < 500, "{} USER handles more", held(GR_USEROBJECTS) - user);
        assert!(held(GR_GDIOBJECTS) - gdi < 500, "{} GDI handles more", held(GR_GDIOBJECTS) - gdi);
    }
}
