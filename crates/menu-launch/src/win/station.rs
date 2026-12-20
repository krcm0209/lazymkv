//! A window station of the launcher's own, made new for each launch, and one desktop in it with a name no one can
//! guess. Both name only SYSTEM, the calling user and the container, with a low label; neither handle is inheritable.
//! With the logon group deny-only, the program cannot open the interactive window station or its desktops: no screen,
//! no other window, no shared clipboard.

use std::ptr::null_mut;

#[cfg(test)]
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, CloseWindowStation, HDESK, HWINSTA};

use super::failed;
use super::sid::Sid;
use crate::line::Failure;

/// The first part of the desktop's name; 32 hex digits follow. (The test build that leaves the station out makes no
/// desktop.)
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
pub(crate) const DESKTOP_WORD: &str = "lazymkv-menu-";

/// The station and its desktop, closed (desktop first) when dropped.
#[derive(Debug)]
pub(crate) struct Station {
    station: HWINSTA,
    desktop: HDESK,
    /// `station\desktop`, as a program's start-up information names it.
    name: Option<String>,
}

impl Station {
    /// The desktop's full name, `station\desktop`, for the program's start-up information. None only in the test build
    /// that leaves the station out (the program then gets the caller's).
    pub(crate) fn desktop_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The station's handle (null in the test build that leaves it out).
    #[cfg(test)]
    pub(crate) fn station_raw(&self) -> HANDLE {
        self.station
    }

    /// The desktop's handle (null in the test build that leaves it out).
    #[cfg(test)]
    pub(crate) fn desktop_raw(&self) -> HANDLE {
        self.desktop
    }

    /// Closes the desktop, then the station, and says whether Windows took both back (the result line reports a
    /// failure: `CloseDesktop`, `CloseWindowStation`). Both are closed whatever the first close answered.
    pub(crate) fn close(mut self) -> Result<(), Failure> {
        let desktop = std::mem::replace(&mut self.desktop, null_mut());
        let station = std::mem::replace(&mut self.station, null_mut());
        let mut first = Ok(());
        if !desktop.is_null() {
            // SAFETY: `desktop` was owned by this value and is closed once, here (the field is null from now on).
            if unsafe { CloseDesktop(desktop) } == 0 {
                first = Err(failed("CloseDesktop"));
            }
        }
        if !station.is_null() {
            // SAFETY: as above, for the station, which is not this process's own (it was given back when made).
            if unsafe { CloseWindowStation(station) } == 0 && first.is_ok() {
                first = Err(failed("CloseWindowStation"));
            }
        }
        first
    }
}

impl Drop for Station {
    fn drop(&mut self) {
        if !self.desktop.is_null() {
            // SAFETY: the desktop handle is owned by this value and closed once, here.
            unsafe { CloseDesktop(self.desktop) };
        }
        if !self.station.is_null() {
            // SAFETY: the station handle is owned by this value and closed once, here; it is not this process's own.
            unsafe { CloseWindowStation(self.station) };
        }
    }
}

/// A new window station (made new: one that exists already is a failure) and one desktop in it, both naming only
/// SYSTEM, `user` and `container`, with a low label that no lower writer may write up to. The desktop is made while
/// the new station is this process's own; the old one is put back at once, and a failure to put it back is a failure
/// (its station is then kept open: closing the station a process is on fails). The desktop's name is the product's
/// word and the 32 hex digits of a fresh GUID.
/// Test builds only: one station is made at a time in a test process (`own` switches the process's station).
#[cfg(all(test, not(lazymkv_menu_launch_leaves_out = "station")))]
static TEST_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
pub(crate) fn own(container: &Sid, user: &Sid) -> Result<Station, Failure> {
    use std::mem::size_of;
    use std::ptr::null;

    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::{LocalFree, GENERIC_ALL};
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::Storage::FileSystem::READ_CONTROL;
    use windows_sys::Win32::System::Com::CoCreateGuid;
    use windows_sys::Win32::System::StationsAndDesktops::{
        CreateDesktopW, CreateWindowStationW, GetProcessWindowStation, GetUserObjectInformationW,
        SetProcessWindowStation, UOI_NAME,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{CWF_CREATE_ONLY, WINSTA_ALL_ACCESS};

    use super::{hr_error, last_error, sid, wide};

    // The process's window station is the whole process's: tests that make a station (this module's, and the launch
    // run in-process by `launch`'s tests) take turns.
    #[cfg(test)]
    let _turn = TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());

    /// A security descriptor made from text, freed when dropped.
    struct Descriptor(PSECURITY_DESCRIPTOR);

    impl Drop for Descriptor {
        fn drop(&mut self) {
            // SAFETY: the descriptor was allocated by the conversion with LocalAlloc and is freed once, here.
            unsafe { LocalFree(self.0) };
        }
    }

    // SAFETY: the call takes nothing and returns the process's station, a handle not to be closed, or null.
    let old = unsafe { GetProcessWindowStation() };
    if old.is_null() {
        return Err(failed("GetProcessWindowStation"));
    }
    let (u, c) = (sid::text(user)?, sid::text(container)?);
    let text = wide(&format!("D:P(A;;GA;;;SY)(A;;GA;;;{u})(A;;GA;;;{c})S:(ML;;NW;;;LW)"));
    let mut psd: PSECURITY_DESCRIPTOR = null_mut();
    // SAFETY: `text` is NUL-terminated and outlives the call; the call writes a descriptor it allocated with
    // LocalAlloc to `psd`, owned below; the size is not asked for.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), SDDL_REVISION_1, &mut psd, null_mut())
    };
    if made == 0 || psd.is_null() {
        return Err(failed("ConvertStringSecurityDescriptorToSecurityDescriptorW"));
    }
    let descriptor = Descriptor(psd);
    let sa = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let mut g = GUID::from_u128(0);
    // SAFETY: the call writes a new GUID to `g`.
    let hr = unsafe { CoCreateGuid(&mut g) };
    if hr < 0 {
        return Err(Failure { call: "CoCreateGuid", error: hr_error(hr) });
    }
    let tail: String = g.data4.iter().map(|b| format!("{b:02x}")).collect();
    let dname = format!("{DESKTOP_WORD}{:08x}{:04x}{:04x}{tail}", g.data1, g.data2, g.data3);
    // READ_CONTROL as well as all of a station's own rights, so that the station's list can be read back.
    let access = WINSTA_ALL_ACCESS as u32 | READ_CONTROL;
    // SAFETY: a null name lets Windows name the station; CWF_CREATE_ONLY makes it new; `sa` and the descriptor it
    // points at outlive the call; the handle is not inheritable. The call returns a new handle or null.
    let raw = unsafe { CreateWindowStationW(null(), CWF_CREATE_ONLY, access, &sa) };
    if raw.is_null() {
        return Err(failed("CreateWindowStationW"));
    }
    let mut made = Station { station: raw, desktop: null_mut(), name: None };
    let mut sname = [0u16; 256];
    let mut need = 0u32;
    let (p, n) = (sname.as_mut_ptr().cast(), size_of_val(&sname) as u32);
    // SAFETY: the station handle is open; `sname` holds the `n` bytes passed; the call writes the station's
    // NUL-terminated name into it.
    if unsafe { GetUserObjectInformationW(made.station, UOI_NAME, p, n, &mut need) } == 0 {
        return Err(failed("GetUserObjectInformationW"));
    }
    let len = sname.iter().position(|&c| c == 0).unwrap_or(sname.len());
    let sname =
        String::from_utf16(&sname[..len]).map_err(|_| Failure { call: "GetUserObjectInformationW", error: 0 })?;
    // SAFETY: the station handle is open; the process is moved to it only until the desktop is made.
    if unsafe { SetProcessWindowStation(made.station) } == 0 {
        return Err(failed("SetProcessWindowStation"));
    }
    let dwide = wide(&dname);
    // SAFETY: `dwide` is NUL-terminated and outlives the call; no device or mode is given; `sa` and its descriptor
    // outlive the call; the desktop is made in the station this process is on now. The call returns a handle or null.
    let desk = unsafe { CreateDesktopW(dwide.as_ptr(), null(), null(), 0, GENERIC_ALL, &sa) };
    let desk_error = last_error();
    // SAFETY: `old` is the station this process was on, still open (a process never closes its own station).
    if unsafe { SetProcessWindowStation(old) } == 0 {
        let f = failed("SetProcessWindowStation_restore");
        // The process is still on the new station: its handle stays open, and the desktop's with it.
        made.desktop = desk;
        std::mem::forget(made);
        return Err(f);
    }
    if desk.is_null() {
        return Err(Failure { call: "CreateDesktopW", error: desk_error });
    }
    made.desktop = desk;
    made.name = Some(format!("{sname}\\{dname}"));
    drop(descriptor);
    Ok(made)
}

/// The test build that leaves the station out: nothing is made, and the program gets the caller's station.
#[cfg(lazymkv_menu_launch_leaves_out = "station")]
pub(crate) fn own(_container: &Sid, _user: &Sid) -> Result<Station, Failure> {
    Ok(Station { station: null_mut(), desktop: null_mut(), name: None })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::{acl, sid};
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::Security::Authorization::SE_WINDOW_OBJECT;
    use windows_sys::Win32::Security::WinLocalSystemSid;
    use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;

    /// Each list, read back from the object itself, holds three entries allowing all access: SYSTEM, the user and the
    /// container, and nothing else.
    #[test]
    fn the_station_names_three_identities() {
        let container = sid::container().unwrap();
        let user = sid::user().unwrap();
        let s = match own(&container, &user) {
            Err(f) if f.error == ERROR_ACCESS_DENIED => {
                println!("skipped: station: Windows refused it in this session ({} error {})", f.call, f.error);
                return;
            }
            r => r.unwrap(),
        };
        if s.desktop_name().is_none() {
            println!("skipped: station: this test build leaves the station out");
            return;
        }
        let system = sid::well_known(WinLocalSystemSid).unwrap();
        let want = [system.bytes(), user.bytes(), container.bytes()];
        for (what, raw) in [("station", s.station_raw()), ("desktop", s.desktop_raw())] {
            let entries = acl::entries_of(raw, SE_WINDOW_OBJECT).unwrap().expect("no access list");
            assert_eq!(entries.len(), 3, "{what}: {entries:?}");
            for e in &entries {
                assert_eq!(u32::from(e.kind), ACCESS_ALLOWED_ACE_TYPE, "{what}: {e:?}");
                assert!(want.iter().any(|w| e.sid.as_deref() == Some(w.as_slice())), "{what}: {e:?}");
            }
            for w in &want {
                assert!(entries.iter().any(|e| e.sid.as_deref() == Some(w.as_slice())), "{what}: one is missing");
            }
        }
        let name = s.desktop_name().unwrap().to_string();
        let (station, desktop) = name.split_once('\\').expect("no backslash in the desktop's name");
        assert!(!station.is_empty());
        assert_eq!(desktop.len(), DESKTOP_WORD.len() + 32, "{desktop}");
        assert!(desktop.starts_with(DESKTOP_WORD));
        assert!(desktop[DESKTOP_WORD.len()..].bytes().all(|b| b.is_ascii_hexdigit()), "{desktop}");
        s.close().unwrap();
    }
}
