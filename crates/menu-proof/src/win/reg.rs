//! The registry: reading a key's counts, and writing (then deleting) one value under a key.

use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, REG_SAM_FLAGS,
};

use super::{z, zs};
use crate::probe::{Hive, Report};

/// The value `regwrite` makes and deletes.
const VALUE_NAME: &str = "lazymkv-probe";

/// An open registry key, closed when dropped.
pub(super) struct Key(HKEY);

impl Key {
    /// Opens `key` under `hive` for `access`; the error code otherwise.
    pub(super) fn open(hive: Hive, key: &[u16], access: REG_SAM_FLAGS) -> Result<Key, u32> {
        let root = match hive {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        };
        let key = z(key);
        let mut k: HKEY = null_mut();
        // SAFETY: `root` is a predefined key; `key` is NUL-terminated; `k` receives the opened key.
        let e = unsafe { RegOpenKeyExW(root, key.as_ptr(), 0, access, &mut k) };
        if e != 0 {
            return Err(e);
        }
        Ok(Key(k))
    }

    /// Closes the key; the error code when Windows did not take it back.
    pub(super) fn close(self) -> Result<(), u32> {
        let k = self.0;
        std::mem::forget(self);
        // SAFETY: `k` was owned by the `Key` just forgotten and is closed once, here.
        match unsafe { RegCloseKey(k) } {
            0 => Ok(()),
            e => Err(e),
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key is owned by this value and closed once, here.
        unsafe { RegCloseKey(self.0) };
    }
}

/// `reg KEY`: open the key to read its values and list its subkeys; `n=` the subkeys and values counted.
pub(crate) fn reg(hive: Hive, key: &[u16]) -> Report {
    let k = match Key::open(hive, key, KEY_QUERY_VALUE | KEY_ENUMERATE_SUB_KEYS) {
        Ok(k) => k,
        Err(e) => return Report::fail(e),
    };
    let (mut subkeys, mut values) = (0u32, 0u32);
    let n = null_mut();
    // SAFETY: the key is open with KEY_QUERY_VALUE; only the two counts are asked for, every other pointer is null.
    let e = unsafe {
        RegQueryInfoKeyW(k.0, null_mut(), n, null(), &mut subkeys, n, n, &mut values, n, n, null_mut(), null_mut())
    };
    if e != 0 {
        return Report::fail(e);
    }
    match k.close() {
        Ok(()) => Report::ok(Some(i64::from(subkeys) + i64::from(values))),
        Err(e) => Report::fail(e),
    }
}

/// `regwrite KEY`: make the value `lazymkv-probe` (a DWORD of 1) under the key and delete it again; once it exists,
/// a later failure is `error <code> q=delete|close`.
pub(crate) fn regwrite(hive: Hive, key: &[u16]) -> Report {
    let k = match Key::open(hive, key, KEY_SET_VALUE) {
        Ok(k) => k,
        Err(e) => return Report::fail(e),
    };
    let name = zs(VALUE_NAME);
    let one = 1u32.to_le_bytes();
    // SAFETY: the key is open with KEY_SET_VALUE; `name` is NUL-terminated; the data is four bytes.
    let e = unsafe { RegSetValueExW(k.0, name.as_ptr(), 0, REG_DWORD, one.as_ptr(), 4) };
    if e != 0 {
        return Report::fail(e);
    }
    // SAFETY: as above; the value just made is deleted.
    let d = unsafe { RegDeleteValueW(k.0, name.as_ptr()) };
    let c = k.close();
    if d != 0 {
        return Report::step(d, "delete");
    }
    match c {
        Ok(()) => Report::ok(None),
        Err(e) => Report::step(e, "close"),
    }
}
