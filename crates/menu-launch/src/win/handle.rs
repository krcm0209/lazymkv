//! The owned handle: closed when dropped, never inheritable unless a call made it so by name.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};

use super::failed;
use crate::line::Failure;

/// An open kernel handle that nothing else owns. Every handle of the launcher's own is made without inheritance (a
/// null security-attributes pointer, or no `OBJ_INHERIT`), so a started program receives only what its handle list
/// names.
#[derive(Debug)]
pub(crate) struct Handle(HANDLE);

impl Handle {
    /// Takes ownership of `raw`, the result of a call that opens or makes something. None for the two values a call
    /// returns on a failure (null and `INVALID_HANDLE_VALUE`), so that no failed result is ever closed.
    ///
    /// # Safety
    /// `raw` is null, `INVALID_HANDLE_VALUE`, or an open handle that the caller owns and hands over: nothing else
    /// closes it.
    pub(crate) unsafe fn adopt(raw: HANDLE) -> Option<Handle> {
        if raw.is_null() || raw == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(Handle(raw))
        }
    }

    /// The raw value, for a call; the handle stays owned here.
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }

    /// Closes the handle and says whether Windows took it back, for the few closes whose failure the result line
    /// reports (the lock's, Task 5).
    pub(crate) fn close(self) -> Result<(), Failure> {
        let raw = self.0;
        std::mem::forget(self);
        // SAFETY: `raw` was owned by the `Handle` just forgotten, so it is open and closed exactly once, here.
        if unsafe { CloseHandle(raw) } == 0 {
            return Err(failed("CloseHandle"));
        }
        Ok(())
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a `Handle` holds an open handle it owns (`adopt`), closed once, here; a failure to close leaves
        // nothing to undo.
        unsafe { CloseHandle(self.0) };
    }
}
