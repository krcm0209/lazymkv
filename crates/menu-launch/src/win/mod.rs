//! The launcher's Windows calls; every one lives in this module tree. Each `unsafe` block holds one call and carries
//! a `// SAFETY:` line; a handle is owned, and closes on drop, from the moment a call returns it.
//!
//! This part holds the files, the access lists and the walks by handle (`handle`, `fs`, `acl`, `walk`), the
//! container's and the user's identities (`sid`) and the few system readings a run needs (`sys`); and the
//! containment itself: the restricted token (`token`), the window station and desktop (`station`), the job (`job`), the
//! suspended process (`process`), the read-back on it (`check`) and the container's profile (`profile`).

// Task 3 makes these modules; Task 4 and Task 5 call them, and remove this allowance when every item has a caller.
#![allow(dead_code)]

use windows_sys::Win32::Foundation::{GetLastError, HANDLE};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use crate::line::Failure;

pub(crate) mod acl;
pub(crate) mod check;
pub(crate) mod fs;
pub(crate) mod handle;
pub(crate) mod job;
pub(crate) mod process;
pub(crate) mod profile;
pub(crate) mod sid;
pub(crate) mod station;
pub(crate) mod sys;
pub(crate) mod token;
pub(crate) mod walk;

pub(crate) use handle::Handle;

/// The calling thread's last error code, read first after the call whose error it is.
pub(crate) fn last_error() -> u32 {
    // SAFETY: GetLastError takes nothing and reads the calling thread's last error.
    unsafe { GetLastError() }
}

/// This process's pseudo-handle, which needs no closing.
pub(crate) fn this_process() -> HANDLE {
    // SAFETY: GetCurrentProcess takes nothing and returns a constant pseudo-handle for the calling process.
    unsafe { GetCurrentProcess() }
}

/// The failure of `call` with its last error.
pub(crate) fn failed(call: &'static str) -> Failure {
    Failure { call, error: last_error() }
}

/// The error code of a failed HRESULT, as the result line gives it: the Win32 code when the facility (bits 16 to 26)
/// is Win32, else the whole value.
pub(crate) fn hr_error(hr: i32) -> u32 {
    let v = hr as u32;
    if (v >> 16) & 0x7FF == 7 {
        v & 0xFFFF
    } else {
        v
    }
}

/// The HRESULT Windows gives for the Win32 error `code` (`HRESULT_FROM_WIN32`).
pub(crate) fn hr_from(code: u32) -> i32 {
    if code == 0 {
        0
    } else {
        ((code & 0xFFFF) | (7 << 16) | 0x8000_0000) as i32
    }
}

/// `text` as UTF-16 units with a terminating NUL.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A fresh folder of its own under the system's temporary folder for one Windows test, spelled as Windows names it
/// (the temporary folder's own spelling may hold a short name), removed with everything in it when dropped.
#[cfg(test)]
pub(crate) mod scratch {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    pub(crate) struct Scratch {
        path: PathBuf,
    }

    impl Scratch {
        pub(crate) fn new(test: &str) -> Scratch {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let base = std::env::temp_dir().join(format!("lazymkv-menu-launch-{}-{n}-{test}", std::process::id()));
            std::fs::create_dir(&base).expect("the test's folder could not be made");
            let real = std::fs::canonicalize(&base).expect("the test's folder could not be read back");
            let text = real.to_str().expect("the temporary folder is not Unicode").to_string();
            let text = text.strip_prefix(r"\\?\").unwrap_or(&text).to_string();
            Scratch { path: PathBuf::from(text) }
        }

        pub(crate) fn path(&self) -> &Path {
            &self.path
        }

        /// The folder's path as text, `X:\...`, as `fs::open_folder` takes it.
        pub(crate) fn text(&self) -> String {
            self.path.to_str().unwrap().to_string()
        }

        /// A path inside the folder.
        pub(crate) fn at(&self, rel: &str) -> PathBuf {
            self.path.join(rel)
        }

        pub(crate) fn dir(&self, rel: &str) -> PathBuf {
            let p = self.at(rel);
            std::fs::create_dir_all(&p).unwrap();
            p
        }

        pub(crate) fn file(&self, rel: &str, bytes: usize) -> PathBuf {
            let p = self.at(rel);
            std::fs::write(&p, vec![b'x'; bytes]).unwrap();
            p
        }

        /// A junction at `link` to the folder `target`, both inside this folder; None when Windows made none (the
        /// caller then prints why it skips).
        pub(crate) fn junction(&self, link: &str, target: &Path) -> Option<PathBuf> {
            let at = self.at(link);
            let made = std::process::Command::new("cmd")
                .arg("/c")
                .arg("mklink")
                .arg("/J")
                .arg(&at)
                .arg(target)
                .output()
                .ok()?;
            if made.status.success() && at.symlink_metadata().is_ok() {
                Some(at)
            } else {
                None
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            // A junction is removed as a link: std does not follow it.
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
