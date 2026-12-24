//! The window station and the desktop a contained program is started on. The desktop is the launch's own: made new each
//! time, with a name no one can guess, naming only SYSTEM, the calling user and the container, with a low label. The
//! station is the sign-in's: a user without raised rights cannot name one, so Windows names it after the sign-in, and
//! there is one such name. When the name is free the station is made new; when another program of the same sign-in
//! holds it, that station is joined, and made to admit the user and the container where it does not yet. It is never
//! the interactive station. No handle is inheritable. With the logon group deny-only, the program cannot open the
//! interactive window station or its desktops: no screen, no window of theirs, no clipboard of theirs.

use std::ptr::null_mut;

#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
use windows_sys::Win32::Foundation::GENERIC_ALL;
#[cfg(test)]
use windows_sys::Win32::Foundation::HANDLE;
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
use windows_sys::Win32::Storage::FileSystem::READ_CONTROL;
#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, CloseWindowStation, HDESK, HWINSTA};
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
use windows_sys::Win32::System::SystemServices::ACCESS_ALLOWED_ACE_TYPE;
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WINSTA_ACCESSGLOBALATOMS, WINSTA_ENUMDESKTOPS, WINSTA_ENUMERATE, WINSTA_READATTRIBUTES,
};

#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
use super::acl::Ace;
use super::failed;
use super::sid::Sid;
use crate::line::Failure;

/// The first part of the desktop's name; 32 hex digits follow. (The test build that leaves the station out makes no
/// desktop.)
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
pub(crate) const DESKTOP_WORD: &str = "lazymkv-menu-";

/// What the container may do with the station (and what the user is given on a joined one that does not admit them):
/// connect to it, read it and use its atoms. A station can outlive the launch that made it, since another program can
/// open it and keep it, so of the standard rights the contained program gets no DELETE, no WRITE_DAC and no
/// WRITE_OWNER. Of a station's nine own rights five are left out: `WINSTA_ACCESSCLIPBOARD`, `WINSTA_CREATEDESKTOP` and
/// `WINSTA_EXITWINDOWS`, each also barred by a limit of the job; and `WINSTA_WRITEATTRIBUTES` and `WINSTA_READSCREEN`,
/// which by Microsoft's table all access does not carry on a noninteractive station either.
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
const JOIN_GRANT: u32 = READ_CONTROL
    | (WINSTA_ENUMDESKTOPS | WINSTA_READATTRIBUTES | WINSTA_ACCESSGLOBALATOMS | WINSTA_ENUMERATE) as u32;

/// The station and its desktop, closed (desktop first) when dropped.
#[derive(Debug)]
pub(crate) struct Station {
    station: HWINSTA,
    desktop: HDESK,
    /// `station\desktop`, as a program's start-up information names it.
    name: Option<String>,
    /// Whether the station's name was taken and the station that held it was joined.
    joined: bool,
    /// Test builds only: the turn (`TEST_TURN`) a station made by `own` holds for as long as it lives; dropped after
    /// both handles are closed.
    #[cfg(all(test, not(lazymkv_menu_launch_leaves_out = "station")))]
    turn: Option<std::sync::MutexGuard<'static, ()>>,
}

impl Station {
    /// The desktop's full name, `station\desktop`, for the program's start-up information. None only in the test build
    /// that leaves the station out (the program then gets the caller's).
    pub(crate) fn desktop_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Whether the station was joined because its name was taken; false when it was made new, and in the test build
    /// that leaves the station out, where nothing is made.
    pub(crate) fn joined(&self) -> bool {
        self.joined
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

/// Test builds only: one test at a time makes, joins or holds a station in a test process (making one switches the
/// process's station, and a held one holds the sign-in's name). A station `own` makes keeps the turn until it is
/// closed; a test that takes the turn itself makes its stations with `make`.
#[cfg(all(test, not(lazymkv_menu_launch_leaves_out = "station")))]
static TEST_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The sign-in's window station, made new or joined, and a new desktop of the launch's own in it (`make`).
#[cfg(all(not(test), not(lazymkv_menu_launch_leaves_out = "station")))]
pub(crate) fn own(container: &Sid, user: &Sid) -> Result<Station, Failure> {
    make(container, user)
}

/// `own` in test builds: the station is made in the test turn and holds it until it is closed.
#[cfg(all(test, not(lazymkv_menu_launch_leaves_out = "station")))]
pub(crate) fn own(container: &Sid, user: &Sid) -> Result<Station, Failure> {
    let turn = TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
    make(container, user).map(|mut made| {
        made.turn = Some(turn);
        made
    })
}

/// Whether `ace` alone lets `who` connect to the station it is on: an allowed entry for exactly that identity, on the
/// station itself (not inherit-only), with all access or at least `JOIN_GRANT`.
#[cfg(any(test, not(lazymkv_menu_launch_leaves_out = "station")))]
fn admits(ace: &Ace, who: &Sid) -> bool {
    u32::from(ace.kind) == ACCESS_ALLOWED_ACE_TYPE
        && ace.applies_here()
        && ace.is_for(who)
        && (ace.mask & GENERIC_ALL != 0 || ace.mask & JOIN_GRANT == JOIN_GRANT)
}

/// Makes the joined station `station` admit each of `identities`, and nothing more: one that no entry admits gets one
/// allowed entry with `JOIN_GRANT`; no entry that is there is removed or changed, and when all are admitted nothing is
/// written. A station with no list at all is a failure, never granted into. The write is not atomic (`add_allowed`), so
/// it is made only when it is needed, and the entries are not taken off again when the launch ends: that would be one
/// more such write on another program's station, and an entry for the container on a station that is not the
/// interactive one admits only the launcher's own contained programs. They end with the station.
#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
fn admit(station: HWINSTA, identities: [&Sid; 2]) -> Result<(), Failure> {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_ACL};
    use windows_sys::Win32::Security::Authorization::SE_WINDOW_OBJECT;

    use super::acl;

    let missing = || -> Result<Vec<(&Sid, u32)>, Failure> {
        let list = acl::entries_of(station, SE_WINDOW_OBJECT)?
            .ok_or(Failure { call: "station_null_dacl", error: ERROR_INVALID_ACL })?;
        let out = identities.into_iter().filter(|who| !list.iter().any(|ace| admits(ace, who)));
        Ok(out.map(|who| (who, JOIN_GRANT)).collect())
    };
    let grants = missing()?;
    if grants.is_empty() {
        return Ok(());
    }
    acl::add_allowed(station, SE_WINDOW_OBJECT, &grants)?;
    if !missing()?.is_empty() {
        return Err(Failure { call: "station_entries", error: ERROR_ACCESS_DENIED });
    }
    Ok(())
}

/// The name Windows gave the open station `station`.
#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
fn name_of(station: HWINSTA) -> Result<String, Failure> {
    use windows_sys::Win32::System::StationsAndDesktops::{GetUserObjectInformationW, UOI_NAME};

    let mut name = [0u16; 256];
    let mut need = 0u32;
    let (p, n) = (name.as_mut_ptr().cast(), size_of_val(&name) as u32);
    // SAFETY: the station handle is open; `name` holds the `n` bytes passed; the call writes the station's
    // NUL-terminated name into it.
    if unsafe { GetUserObjectInformationW(station, UOI_NAME, p, n, &mut need) } == 0 {
        return Err(failed("GetUserObjectInformationW"));
    }
    let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    String::from_utf16(&name[..len]).map_err(|_| Failure { call: "GetUserObjectInformationW", error: 0 })
}

/// A security descriptor made from text, freed when dropped.
#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
struct Descriptor(PSECURITY_DESCRIPTOR);

#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
impl Descriptor {
    fn from_text(text: &str) -> Result<Descriptor, Failure> {
        use windows_sys::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
        };

        let text = super::wide(text);
        let mut psd: PSECURITY_DESCRIPTOR = null_mut();
        let out = &mut psd;
        // SAFETY: `text` is NUL-terminated and outlives the call; the call writes a descriptor it allocated with
        // LocalAlloc to `psd`, owned below; the size is not asked for.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(text.as_ptr(), SDDL_REVISION_1, out, null_mut())
        };
        if made == 0 || psd.is_null() {
            return Err(failed("ConvertStringSecurityDescriptorToSecurityDescriptorW"));
        }
        Ok(Descriptor(psd))
    }

    /// The attributes of an object made with this descriptor, its handle not inheritable. They hold for as long as
    /// the descriptor lives.
    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the descriptor was allocated by the conversion with LocalAlloc and is freed once, here.
        unsafe { windows_sys::Win32::Foundation::LocalFree(self.0) };
    }
}

/// The body of `own`, which takes no turn (a test that holds the turn itself calls it directly).
///
/// Microsoft's page for `CreateWindowStationW` says that with no name "the system forms a window station name using the
/// logon session identifier for the calling process", that only members of Administrators may give a name, and that a
/// station of that name that exists already makes the call fail with `CWF_CREATE_ONLY` and is opened without it. So the
/// name is one per sign-in, and another program of the sign-in can hold it for as long as it runs. The first try makes
/// the station new. When the name is taken (`ERROR_ALREADY_EXISTS`) the station is joined at once, with only the rights
/// the launcher needs on it, and made to admit the program (`admit`). Should the other station end between the two
/// calls, the second makes a new one with the launch's own list; it is still called joined.
///
/// A station made here names SYSTEM and `user` with all access and `container` with `JOIN_GRANT`; the desktop, which
/// ends with the launch, names all three with all access. Both have a low label that no lower writer may write up to.
/// The desktop is made while the station is this process's own; the old one is put back at once, and a failure to put
/// it back is a failure (both handles are then kept open: closing the station a process is on fails). The desktop's
/// name is the product's word and the 32 hex digits of a fresh GUID.
#[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
fn make(container: &Sid, user: &Sid) -> Result<Station, Failure> {
    use std::ptr::null;

    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::ERROR_ALREADY_EXISTS;
    use windows_sys::Win32::Storage::FileSystem::WRITE_DAC;
    use windows_sys::Win32::System::Com::CoCreateGuid;
    use windows_sys::Win32::System::StationsAndDesktops::{
        CreateDesktopW, CreateWindowStationW, GetProcessWindowStation, SetProcessWindowStation,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{CWF_CREATE_ONLY, WINSTA_ALL_ACCESS, WINSTA_CREATEDESKTOP};

    use super::{hr_error, last_error, sid, wide};

    /// All of a station's own rights, and READ_CONTROL so that its list can be read back.
    const NEW_ACCESS: u32 = WINSTA_ALL_ACCESS as u32 | READ_CONTROL;
    /// What the launcher needs on a joined station: its list read and added to, its name read, a desktop made in it.
    const JOIN_ACCESS: u32 = READ_CONTROL | WRITE_DAC | (WINSTA_READATTRIBUTES | WINSTA_CREATEDESKTOP) as u32;

    // SAFETY: the call takes nothing and returns the process's station, a handle not to be closed, or null.
    let old = unsafe { GetProcessWindowStation() };
    if old.is_null() {
        return Err(failed("GetProcessWindowStation"));
    }
    let (u, c) = (sid::text(user)?, sid::text(container)?);
    let on_station = Descriptor::from_text(&format!(
        "D:P(A;;GA;;;SY)(A;;GA;;;{u})(A;;0x{JOIN_GRANT:08x};;;{c})S:(ML;;NW;;;LW)"
    ))?;
    let on_desktop = Descriptor::from_text(&format!("D:P(A;;GA;;;SY)(A;;GA;;;{u})(A;;GA;;;{c})S:(ML;;NW;;;LW)"))?;
    let (station_sa, desktop_sa) = (on_station.attributes(), on_desktop.attributes());
    let mut g = GUID::from_u128(0);
    // SAFETY: the call writes a new GUID to `g`.
    let hr = unsafe { CoCreateGuid(&mut g) };
    if hr < 0 {
        return Err(Failure { call: "CoCreateGuid", error: hr_error(hr) });
    }
    let tail: String = g.data4.iter().map(|b| format!("{b:02x}")).collect();
    let dname = format!("{DESKTOP_WORD}{:08x}{:04x}{:04x}{tail}", g.data1, g.data2, g.data3);
    let mut joined = false;
    // SAFETY: a null name lets Windows name the station; CWF_CREATE_ONLY makes it new; `station_sa` and the descriptor
    // it points at outlive the call; the handle is not inheritable. The call returns a new handle or null.
    let mut raw = unsafe { CreateWindowStationW(null(), CWF_CREATE_ONLY, NEW_ACCESS, &station_sa) };
    if raw.is_null() {
        let error = last_error();
        if error != ERROR_ALREADY_EXISTS {
            return Err(Failure { call: "CreateWindowStationW", error });
        }
        joined = true;
        // SAFETY: as above, but with no flag the call opens the station of the sign-in's name, or makes it new when it
        // is gone by now. The call returns a new handle or null.
        raw = unsafe { CreateWindowStationW(null(), 0, JOIN_ACCESS, &station_sa) };
        if raw.is_null() {
            return Err(failed("CreateWindowStationW_join"));
        }
    }
    let mut made = Station {
        station: raw,
        desktop: null_mut(),
        name: None,
        joined,
        #[cfg(test)]
        turn: None,
    };
    if joined {
        admit(made.station, [user, container])?;
    }
    let sname = name_of(made.station)?;
    // SAFETY: the station handle is open; the process is moved to it only until the desktop is made.
    if unsafe { SetProcessWindowStation(made.station) } == 0 {
        return Err(failed("SetProcessWindowStation"));
    }
    let dwide = wide(&dname);
    // SAFETY: `dwide` is NUL-terminated and outlives the call; no device or mode is given; `desktop_sa` and its
    // descriptor outlive the call; the desktop is made in the station this process is on now. The call returns a
    // handle or null.
    let desk = unsafe { CreateDesktopW(dwide.as_ptr(), null(), null(), 0, GENERIC_ALL, &desktop_sa) };
    let desk_error = last_error();
    // SAFETY: `old` is the station this process was on, still open (a process never closes its own station).
    if unsafe { SetProcessWindowStation(old) } == 0 {
        let f = failed("SetProcessWindowStation_restore");
        // The process is still on the other station: its handle stays open, and the desktop's with it.
        made.desktop = desk;
        std::mem::forget(made);
        return Err(f);
    }
    if desk.is_null() {
        return Err(Failure { call: "CreateDesktopW", error: desk_error });
    }
    made.desktop = desk;
    made.name = Some(format!("{sname}\\{dname}"));
    Ok(made)
}

/// The test build that leaves the station out: nothing is made, and the program gets the caller's station.
#[cfg(lazymkv_menu_launch_leaves_out = "station")]
pub(crate) fn own(_container: &Sid, _user: &Sid) -> Result<Station, Failure> {
    Ok(Station { station: null_mut(), desktop: null_mut(), name: None, joined: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::{acl, sid};
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::Security::Authorization::SE_WINDOW_OBJECT;
    use windows_sys::Win32::Security::{WinLocalSystemSid, INHERIT_ONLY_ACE};
    use windows_sys::Win32::Storage::FileSystem::WRITE_DAC;
    use windows_sys::Win32::System::SystemServices::ACCESS_DENIED_ACE_TYPE;

    /// What `made` holds, or None (with the reason printed) when Windows refuses to make a station in this session. A
    /// refused join, or entries that did not take, is a failure.
    fn made_or_skip<T>(made: Result<T, Failure>, test: &str) -> Option<T> {
        match made {
            Err(f) if f == Failure { call: "CreateWindowStationW", error: ERROR_ACCESS_DENIED } => {
                println!("skipped: {test}: Windows refused it in this session ({} error {})", f.call, f.error);
                None
            }
            Err(f) => panic!("{test}: {} error {}", f.call, f.error),
            Ok(t) => Some(t),
        }
    }

    fn list_of(raw: HANDLE) -> Vec<Ace> {
        acl::entries_of(raw, SE_WINDOW_OBJECT).unwrap().expect("no access list")
    }

    /// The masks of SYSTEM's, the user's and the container's entry on `raw`, in that order, whose list holds one
    /// allowed entry without flags for each of the three and nothing else.
    fn three_masks(what: &str, raw: HANDLE, container: &Sid, user: &Sid) -> [u32; 3] {
        let system = sid::well_known(WinLocalSystemSid).unwrap();
        let entries = list_of(raw);
        assert_eq!(entries.len(), 3, "{what}: {entries:?}");
        for e in &entries {
            assert_eq!((u32::from(e.kind), e.flags), (ACCESS_ALLOWED_ACE_TYPE, 0), "{what}: {e:?}");
        }
        [&system, user, container].map(|who| {
            let mine: Vec<&Ace> = entries.iter().filter(|e| e.is_for(who)).collect();
            assert_eq!(mine.len(), 1, "{what}: not one entry for {who:?}: {entries:?}");
            mine[0].mask
        })
    }

    /// The desktop is the launch's own whatever the station is: the three identities, each with all access (which
    /// Windows may show as the rights it stands for, so the three are compared with each other).
    fn assert_own_desktop(s: &Station, container: &Sid, user: &Sid) {
        let [system, user, container] = three_masks("desktop", s.desktop_raw(), container, user);
        assert!(system == user && user == container, "desktop: {system:#x} {user:#x} {container:#x}");
        assert!(system & GENERIC_ALL != 0 || system & WRITE_DAC != 0, "desktop: {system:#x} is not all access");
    }

    /// The desktop's three entries allow all access. The station's do too for SYSTEM and the user, and give the
    /// container exactly `JOIN_GRANT`. When another program of the sign-in holds the station's name while this runs,
    /// the station is that program's, and only its admitting the two identities is asked.
    #[test]
    fn the_station_names_three_identities() {
        let container = sid::container().unwrap();
        let user = sid::user().unwrap();
        let Some(s) = made_or_skip(own(&container, &user), "station") else { return };
        if s.desktop_name().is_none() {
            println!("skipped: station: this test build leaves the station out");
            return;
        }
        if s.joined() {
            let list = list_of(s.station_raw());
            for who in [&user, &container] {
                assert!(list.iter().any(|e| admits(e, who)), "the joined station does not admit {who:?}: {list:?}");
            }
        } else {
            let [sy, us, co] = three_masks("station", s.station_raw(), &container, &user);
            assert_eq!(co, JOIN_GRANT, "station: the container holds {co:#x}");
            for (who, mask) in [("SYSTEM", sy), ("the user", us)] {
                let need = WRITE_DAC | JOIN_GRANT;
                assert_eq!(mask & need, need, "station: {who} holds {mask:#x}");
            }
            assert_eq!(sy, us, "station: SYSTEM holds {sy:#x} and the user {us:#x}");
        }
        assert_own_desktop(&s, &container, &user);
        let name = s.desktop_name().unwrap().to_string();
        let (station, desktop) = name.split_once('\\').expect("no backslash in the desktop's name");
        assert!(!station.is_empty());
        assert_eq!(desktop.len(), DESKTOP_WORD.len() + 32, "{desktop}");
        assert!(desktop.starts_with(DESKTOP_WORD));
        assert!(desktop[DESKTOP_WORD.len()..].bytes().all(|b| b.is_ascii_hexdigit()), "{desktop}");
        s.close().unwrap();
    }

    #[test]
    fn an_entry_admits_only_its_own_identity_with_enough_rights() {
        let (who, other) = (sid::container().unwrap(), sid::user().unwrap());
        let ace = |kind: u32, flags: u8, mask: u32| Ace { kind: kind as u8, flags, mask, sid: Some(who.bytes()) };
        assert_eq!(JOIN_GRANT, 0x0002_0123);
        assert!(admits(&ace(ACCESS_ALLOWED_ACE_TYPE, 0, GENERIC_ALL), &who));
        assert!(admits(&ace(ACCESS_ALLOWED_ACE_TYPE, 0, JOIN_GRANT), &who));
        assert!(admits(&ace(ACCESS_ALLOWED_ACE_TYPE, 0, JOIN_GRANT | WRITE_DAC), &who));
        for bit in (0..32).map(|i| 1u32 << i).filter(|bit| JOIN_GRANT & bit != 0) {
            assert!(!admits(&ace(ACCESS_ALLOWED_ACE_TYPE, 0, JOIN_GRANT & !bit), &who), "without {bit:#x}");
        }
        assert!(!admits(&ace(ACCESS_ALLOWED_ACE_TYPE, INHERIT_ONLY_ACE as u8, GENERIC_ALL), &who));
        assert!(!admits(&ace(ACCESS_DENIED_ACE_TYPE, 0, GENERIC_ALL), &who));
        assert!(!admits(&ace(ACCESS_ALLOWED_ACE_TYPE, 0, GENERIC_ALL), &other));
        assert!(!admits(&Ace { kind: ACCESS_ALLOWED_ACE_TYPE as u8, flags: 0, mask: GENERIC_ALL, sid: None }, &who));
    }

    /// A station held the way another program of the sign-in holds one, closed when dropped.
    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    struct Held(HWINSTA);

    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: the station handle is owned by this value and closed once, here; it is not this process's own.
            unsafe { CloseWindowStation(self.0) };
        }
    }

    /// Makes the sign-in's station (or opens it, when it is there) as a Chromium-based program does for its own
    /// contained processes: no name, no flag, and the access list of this process's own station.
    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    fn hold_as_another_program() -> Result<Held, Failure> {
        use std::ptr::null;
        use windows_sys::Win32::Foundation::{LocalFree, GENERIC_READ};
        use windows_sys::Win32::Security::Authorization::GetSecurityInfo;
        use windows_sys::Win32::Security::{
            InitializeSecurityDescriptor, SetSecurityDescriptorDacl, ACL, DACL_SECURITY_INFORMATION,
            SECURITY_DESCRIPTOR,
        };
        use windows_sys::Win32::System::StationsAndDesktops::{CreateWindowStationW, GetProcessWindowStation};
        use windows_sys::Win32::System::SystemServices::SECURITY_DESCRIPTOR_REVISION;
        use windows_sys::Win32::UI::WindowsAndMessaging::WINSTA_CREATEDESKTOP;

        // SAFETY: the call takes nothing and returns the process's station, a handle not to be closed.
        let own = unsafe { GetProcessWindowStation() };
        let mut dacl: *mut ACL = null_mut();
        let mut read: PSECURITY_DESCRIPTOR = null_mut();
        let (what, none) = (DACL_SECURITY_INFORMATION, null_mut());
        // SAFETY: `own` is this process's open station; the call writes the list, which points into the descriptor it
        // allocates with LocalAlloc, freed below; the other parts are not asked for.
        let e = unsafe {
            GetSecurityInfo(own, SE_WINDOW_OBJECT, what, none, null_mut(), &mut dacl, null_mut(), &mut read)
        };
        assert_eq!(e, 0, "the list of this process's own station could not be read");
        assert!(!dacl.is_null(), "this process's own station has no access list");
        // SAFETY: SECURITY_DESCRIPTOR is plain data, for which all zeroes is a valid value; it is initialised below.
        let mut sd: SECURITY_DESCRIPTOR = unsafe { std::mem::zeroed() };
        let psd: PSECURITY_DESCRIPTOR = (&mut sd as *mut SECURITY_DESCRIPTOR).cast();
        // SAFETY: `sd` is a SECURITY_DESCRIPTOR the call initialises in place.
        assert_ne!(unsafe { InitializeSecurityDescriptor(psd, SECURITY_DESCRIPTOR_REVISION) }, 0);
        // SAFETY: `sd` is initialised; `dacl` is a valid list that lives until `read` is freed below.
        assert_ne!(unsafe { SetSecurityDescriptorDacl(psd, 1, dacl, 0) }, 0);
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: psd,
            bInheritHandle: 0,
        };
        // SAFETY: a null name lets Windows name the station; `sa`, the descriptor and the list outlive the call, which
        // returns a new handle or null.
        let raw = unsafe { CreateWindowStationW(null(), 0, GENERIC_READ | WINSTA_CREATEDESKTOP as u32, &sa) };
        let made = if raw.is_null() { Err(failed("CreateWindowStationW")) } else { Ok(Held(raw)) };
        // SAFETY: `read` was allocated by GetSecurityInfo with LocalAlloc and is freed once, here; nothing uses `dacl`
        // after.
        unsafe { LocalFree(read) };
        made
    }

    /// The entries of `after` that are not in `before`; every entry of `before` must be in `after`, unchanged and in
    /// the same order.
    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    fn added(before: &[Ace], after: &[Ace]) -> Vec<Ace> {
        let mut old = before.iter().peekable();
        let new = after.iter().filter(|a| old.next_if(|b| b == a).is_none()).cloned().collect();
        assert!(old.peek().is_none(), "an old entry is gone, changed or moved: before {before:?} after {after:?}");
        new
    }

    /// The entry a joined station is given for `who`.
    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    fn join_entry(who: &Sid) -> Ace {
        Ace { kind: ACCESS_ALLOWED_ACE_TYPE as u8, flags: 0, mask: JOIN_GRANT, sid: Some(who.bytes()) }
    }

    /// While another program of the sign-in holds the station's name, the station is joined: the desktop is made in it,
    /// its list gains only what admits the user and the container, and a second launch writes nothing.
    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    #[test]
    fn a_taken_name_is_joined() {
        let (container, user) = (sid::container().unwrap(), sid::user().unwrap());
        let _turn = TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(held) = made_or_skip(hold_as_another_program(), "a taken name") else { return };
        let before = list_of(held.0);
        let s = make(&container, &user).unwrap();
        assert!(s.joined(), "a second station was made beside the held one");
        let start = format!("{}\\", name_of(held.0).unwrap());
        let name = s.desktop_name().expect("no desktop name");
        assert!(name.starts_with(&start), "{name} is not in {start}");
        let after = list_of(held.0);
        for who in [&user, &container] {
            assert!(after.iter().any(|e| admits(e, who)), "the held station does not admit {who:?}: {after:?}");
        }
        // Exactly the identities the list did not admit before were given an entry, one each.
        let missing = [&user, &container].into_iter().filter(|who| !before.iter().any(|e| admits(e, who)));
        let want: Vec<Ace> = missing.map(join_entry).collect();
        assert_eq!(added(&before, &after), want, "before {before:?} after {after:?}");
        if want.is_empty() {
            println!("note: the held station's list already admitted both; no write was made");
        }
        assert_own_desktop(&s, &container, &user);
        s.close().unwrap();
        let s = make(&container, &user).unwrap();
        assert!(s.joined(), "a second station was made beside the held one");
        assert_eq!(list_of(held.0), after, "the second launch changed the list");
        s.close().unwrap();
    }

    /// A held station whose list admits the user and not the container gets the container's entry and nothing else:
    /// here the write is made wherever the sign-in's name is free.
    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    #[test]
    fn a_joined_station_gets_the_missing_entry() {
        use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GENERIC_READ};
        use windows_sys::Win32::System::StationsAndDesktops::CreateWindowStationW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{CWF_CREATE_ONLY, WINSTA_CREATEDESKTOP};

        let (container, user) = (sid::container().unwrap(), sid::user().unwrap());
        let _turn = TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let text = format!("D:P(A;;GA;;;SY)(A;;GA;;;{})", sid::text(&user).unwrap());
        let descriptor = Descriptor::from_text(&text).unwrap();
        let sa = descriptor.attributes();
        let access = GENERIC_READ | WINSTA_CREATEDESKTOP as u32;
        // SAFETY: a null name lets Windows name the station; `sa` and its descriptor outlive the call, which returns a
        // new handle or null.
        let raw = unsafe { CreateWindowStationW(std::ptr::null(), CWF_CREATE_ONLY, access, &sa) };
        let made = if raw.is_null() { Err(failed("CreateWindowStationW")) } else { Ok(Held(raw)) };
        if matches!(made, Err(f) if f.error == ERROR_ALREADY_EXISTS) {
            println!("skipped: a missing entry: another program of this sign-in holds the station's name");
            return;
        }
        let Some(held) = made_or_skip(made, "a missing entry") else { return };
        let before = list_of(held.0);
        assert_eq!(before.len(), 2, "{before:?}");
        assert!(before.iter().any(|e| admits(e, &user)), "the user is not admitted: {before:?}");
        assert!(!before.iter().any(|e| admits(e, &container)), "the container is admitted already: {before:?}");
        let s = make(&container, &user).unwrap();
        assert!(s.joined(), "a second station was made beside the held one");
        let after = list_of(held.0);
        assert_eq!(added(&before, &after), [join_entry(&container)], "before {before:?} after {after:?}");
        assert_own_desktop(&s, &container, &user);
        s.close().unwrap();
    }

    /// A station a launch made admits the next launch as it is.
    #[cfg(not(lazymkv_menu_launch_leaves_out = "station"))]
    #[test]
    fn a_station_of_ours_is_joined_without_a_write() {
        let (container, user) = (sid::container().unwrap(), sid::user().unwrap());
        let _turn = TEST_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(first) = made_or_skip(make(&container, &user), "a station of ours") else { return };
        let before = list_of(first.station_raw());
        let second = make(&container, &user).unwrap();
        assert!(second.joined(), "a second station was made beside the first");
        assert_ne!(first.desktop_name(), second.desktop_name());
        assert_eq!(list_of(first.station_raw()), before, "the second launch changed the list");
        assert_own_desktop(&second, &container, &user);
        second.close().unwrap();
        first.close().unwrap();
    }
}
