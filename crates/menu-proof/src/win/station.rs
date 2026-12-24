//! The table holds the sign-in's window station (`--station held`) the way a Chromium-based program of the same sign-in
//! holds it for its own contained processes, so that every launch finds the station's name taken.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{LocalFree, ERROR_ALREADY_EXISTS, ERROR_INVALID_ACL, ERROR_SUCCESS, GENERIC_READ};
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_WINDOW_OBJECT};
use windows_sys::Win32::Security::{
    InitializeSecurityDescriptor, SetSecurityDescriptorDacl, ACL, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
};
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseWindowStation, CreateWindowStationW, GetProcessWindowStation, HWINSTA,
};
use windows_sys::Win32::System::SystemServices::SECURITY_DESCRIPTOR_REVISION;
use windows_sys::Win32::UI::WindowsAndMessaging::{CWF_CREATE_ONLY, WINSTA_CREATEDESKTOP};

use super::last_error;

/// The call that failed and its error.
type Failure = (&'static str, u32);

/// A station's access list, as `GetSecurityInfo` gave it, freed when dropped.
struct List {
    descriptor: PSECURITY_DESCRIPTOR,
    /// Never null; it points into `descriptor`.
    dacl: *mut ACL,
}

impl List {
    /// The list of `station`, whose handle can read it. A station with no list at all is a failure.
    fn of(station: HWINSTA) -> Result<List, Failure> {
        let mut dacl: *mut ACL = null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        let (what, none) = (DACL_SECURITY_INFORMATION, null_mut());
        // SAFETY: `station` is an open station; the call writes the list, which points into the descriptor it allocates
        // with LocalAlloc, owned below; the other parts are not asked for.
        let e = unsafe {
            GetSecurityInfo(station, SE_WINDOW_OBJECT, what, none, null_mut(), &mut dacl, null_mut(), &mut descriptor)
        };
        if e != ERROR_SUCCESS {
            return Err(("GetSecurityInfo", e));
        }
        let list = List { descriptor, dacl };
        if list.dacl.is_null() {
            return Err(("GetSecurityInfo", ERROR_INVALID_ACL));
        }
        Ok(list)
    }

    fn entries(&self) -> u32 {
        // SAFETY: `dacl` is not null and points at the valid list inside `descriptor`, which `self` keeps allocated.
        u32::from(unsafe { (*self.dacl).AceCount })
    }
}

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by GetSecurityInfo with LocalAlloc (or is null, which LocalFree takes)
        // and is freed once, here; `dacl` is not used after.
        unsafe { LocalFree(self.descriptor) };
    }
}

/// The held station, let go when dropped.
#[derive(Debug)]
pub(crate) struct Held {
    station: HWINSTA,
    opened: bool,
}

impl Held {
    /// Holds the sign-in's station: made new, or opened when it is there. It has no name of the caller's (Windows names
    /// it after the sign-in), the access list of this process's own station and nothing else of its security, and a
    /// handle that is not inheritable.
    pub(crate) fn hold() -> Result<Held, Failure> {
        const ACCESS: u32 = GENERIC_READ | WINSTA_CREATEDESKTOP as u32;
        // SAFETY: the call takes nothing and returns the process's station, a handle not to be closed, or null.
        let own = unsafe { GetProcessWindowStation() };
        if own.is_null() {
            return Err(("GetProcessWindowStation", last_error()));
        }
        let list = List::of(own)?;
        let mut sd = SECURITY_DESCRIPTOR::default();
        let psd: PSECURITY_DESCRIPTOR = (&mut sd as *mut SECURITY_DESCRIPTOR).cast();
        // SAFETY: `psd` points at a SECURITY_DESCRIPTOR, which the call initialises in place.
        if unsafe { InitializeSecurityDescriptor(psd, SECURITY_DESCRIPTOR_REVISION) } == 0 {
            return Err(("InitializeSecurityDescriptor", last_error()));
        }
        // SAFETY: the descriptor is initialised; `list` keeps the access list allocated until this function ends.
        if unsafe { SetSecurityDescriptorDacl(psd, 1, list.dacl, 0) } == 0 {
            return Err(("SetSecurityDescriptorDacl", last_error()));
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: psd,
            bInheritHandle: 0,
        };
        // SAFETY: a null name lets Windows name the station; `sa`, the descriptor and the list outlive the call, which
        // returns a new handle or null.
        let made = unsafe { CreateWindowStationW(null(), CWF_CREATE_ONLY, ACCESS, &sa) };
        if !made.is_null() {
            return Ok(Held { station: made, opened: false });
        }
        let e = last_error();
        if e != ERROR_ALREADY_EXISTS {
            return Err(("CreateWindowStationW", e));
        }
        // SAFETY: as above; with no flag the call opens the station of the sign-in's name.
        let there = unsafe { CreateWindowStationW(null(), 0, ACCESS, &sa) };
        if there.is_null() {
            return Err(("CreateWindowStationW_open", last_error()));
        }
        Ok(Held { station: there, opened: true })
    }

    /// Whether the station was there already and was opened.
    pub(crate) fn opened(&self) -> bool {
        self.opened
    }

    /// The number of entries in the station's access list now.
    pub(crate) fn entries(&self) -> Result<u32, Failure> {
        List::of(self.station).map(|l| l.entries())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the station handle is owned by this value and closed once, here; it is not this process's own.
        unsafe { CloseWindowStation(self.station) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::until_nul;
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::System::StationsAndDesktops::{GetUserObjectInformationW, UOI_NAME};

    fn name_of(held: &Held) -> String {
        let mut name = [0u16; 256];
        let mut need = 0u32;
        let (p, n) = (name.as_mut_ptr().cast(), std::mem::size_of_val(&name) as u32);
        // SAFETY: the station handle is open; `name` holds the `n` bytes passed; `need` receives the size needed.
        let ok = unsafe { GetUserObjectInformationW(held.station, UOI_NAME, p, n, &mut need) };
        assert_ne!(ok, 0, "the held station's name could not be read: error {}", last_error());
        String::from_utf16(until_nul(&name)).unwrap()
    }

    /// Held, let go and held again; whether each is made or opened depends on what else runs in the sign-in. Skipped
    /// only where Windows refuses this session a station.
    #[test]
    fn a_station_is_held_let_go_and_held_again() {
        let first = match Held::hold() {
            Err(("CreateWindowStationW", ERROR_ACCESS_DENIED)) => {
                println!("skipped: Windows refuses to make a window station in this session (error 5)");
                return;
            }
            other => other.unwrap(),
        };
        let name = name_of(&first);
        assert!(!name.is_empty());
        assert!(first.entries().unwrap() > 0);
        // while it is held, its name is taken
        let second = Held::hold().unwrap();
        assert!(second.opened());
        assert_eq!(name_of(&second), name);
        drop(second);
        drop(first);
        let again = Held::hold().unwrap();
        assert_eq!(name_of(&again), name);
        assert!(again.entries().unwrap() > 0);
    }
}
