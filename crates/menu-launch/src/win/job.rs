//! The job a contained program runs in: one process, a memory limit, killed when the job's handle closes, ended on an
//! unhandled exception, and every user-interface restriction.

use std::marker::PhantomData;
use std::mem::size_of;
use std::ptr::null;
use std::time::Duration;

use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
    JobObjectBasicAccountingInformation, JobObjectBasicAndIoAccountingInformation, JobObjectBasicUIRestrictions,
    JobObjectExtendedLimitInformation, JOBOBJECTINFOCLASS, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_UI_RESTRICTIONS,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS,
    JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES,
    JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
};

use super::{failed, Handle};
use crate::line::Failure;

const MIB: u64 = 1024 * 1024;

/// The job's limits, exactly these (the check compares them for equality).
pub(crate) const JOB_FLAGS: u32 = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
    | JOB_OBJECT_LIMIT_JOB_MEMORY
    | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;

/// All eight user-interface restrictions: no handle of another process's window, no clipboard either way, no
/// system parameter, no display setting, no global atom, no desktop switch, no log-off or shut-down.
pub(crate) const UI_ALL: u32 = JOB_OBJECT_UILIMIT_HANDLES
    | JOB_OBJECT_UILIMIT_READCLIPBOARD
    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
    | JOB_OBJECT_UILIMIT_GLOBALATOMS
    | JOB_OBJECT_UILIMIT_DESKTOP
    | JOB_OBJECT_UILIMIT_EXITWINDOWS;

/// What a job's own information says of its limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) flags: u32,
    pub(crate) active_processes: u32,
    pub(crate) memory_bytes: u64,
    pub(crate) ui: u32,
}

/// An unnamed job with default security, its handle not inheritable.
#[derive(Debug)]
pub(crate) struct Job {
    handle: Handle,
}

impl Job {
    /// A job of one process at most, `mem_mb` MiB of commit for all of it, killed when its handle closes, ended on an
    /// unhandled exception, with every user-interface restriction.
    pub(crate) fn new(mem_mb: u64) -> Result<Job, Failure> {
        // SAFETY: a null security-attributes pointer gives default security and a handle that is not inheritable; a
        // null name makes an unnamed job; the call returns a new handle or null.
        let raw = unsafe { CreateJobObjectW(null(), null()) };
        // SAFETY: `raw` is what CreateJobObjectW just returned: null or a new handle nothing else owns.
        let handle = unsafe { Handle::adopt(raw) }.ok_or_else(|| failed("CreateJobObjectW"))?;
        let mut li = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        li.BasicLimitInformation.LimitFlags = JOB_FLAGS;
        li.BasicLimitInformation.ActiveProcessLimit = 1;
        li.JobMemoryLimit = (mem_mb * MIB) as usize;
        let (p, n) = ((&li as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size_of_val(&li) as u32);
        // SAFETY: `handle` is the new job; `li` is the structure of the class set, its size passed.
        if unsafe { SetInformationJobObject(handle.raw(), JobObjectExtendedLimitInformation, p, n) } == 0 {
            return Err(failed("SetInformationJobObject_limits"));
        }
        let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: UI_ALL };
        let (p, n) = ((&ui as *const JOBOBJECT_BASIC_UI_RESTRICTIONS).cast(), size_of_val(&ui) as u32);
        // SAFETY: as above, for the user-interface restrictions.
        if unsafe { SetInformationJobObject(handle.raw(), JobObjectBasicUIRestrictions, p, n) } == 0 {
            return Err(failed("SetInformationJobObject_ui"));
        }
        Ok(Job { handle })
    }

    pub(crate) fn raw(&self) -> windows_sys::Win32::Foundation::HANDLE {
        self.handle.raw()
    }

    /// The information of `class` into `T`; a failure is `call`.
    fn query<T: Default>(&self, class: JOBOBJECTINFOCLASS, call: &'static str) -> Result<T, Failure> {
        let mut out = T::default();
        let mut got = 0u32;
        let (p, n) = ((&mut out as *mut T).cast(), size_of::<T>() as u32);
        // SAFETY: `out` is the structure of the class asked for, its size passed; the call fills it.
        let ok = unsafe { QueryInformationJobObject(self.handle.raw(), class, p, n, &mut got) };
        if ok == 0 {
            return Err(failed(call));
        }
        Ok(out)
    }

    /// The job's limits as Windows reads them back (the check's two reads, with its two call words).
    pub(crate) fn limits(&self) -> Result<Limits, Failure> {
        let li: JOBOBJECT_EXTENDED_LIMIT_INFORMATION =
            self.query(JobObjectExtendedLimitInformation, "QueryInformationJobObject_limits")?;
        let ui: JOBOBJECT_BASIC_UI_RESTRICTIONS =
            self.query(JobObjectBasicUIRestrictions, "QueryInformationJobObject_ui")?;
        Ok(Limits {
            flags: li.BasicLimitInformation.LimitFlags,
            active_processes: li.BasicLimitInformation.ActiveProcessLimit,
            memory_bytes: li.JobMemoryLimit as u64,
            ui: ui.UIRestrictionsClass,
        })
    }

    /// The most commit the job's processes held at once, in MiB.
    pub(crate) fn peak_mb(&self) -> Result<u64, Failure> {
        let li: JOBOBJECT_EXTENDED_LIMIT_INFORMATION =
            self.query(JobObjectExtendedLimitInformation, "QueryInformationJobObject")?;
        Ok(li.PeakJobMemoryUsed as u64 / MIB)
    }

    /// The bytes the job's processes have written. A failure is for the caller to count as over the cap.
    pub(crate) fn write_bytes(&self) -> Result<u64, Failure> {
        let ai: JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION =
            self.query(JobObjectBasicAndIoAccountingInformation, "QueryInformationJobObject")?;
        Ok(ai.IoInfo.WriteTransferCount)
    }

    /// How many processes are in the job now.
    pub(crate) fn active(&self) -> Result<u32, Failure> {
        let ai: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION =
            self.query(JobObjectBasicAccountingInformation, "QueryInformationJobObject")?;
        Ok(ai.ActiveProcesses)
    }

    /// Ends every process in the job with `code`, then waits, a tenth of a second at a time for at most ten seconds,
    /// until none is left; returns how many are left (0 is the goal). The job's end is not immediate. A process that
    /// is not in the job is the caller's to end (`process::Suspended::end`).
    pub(crate) fn end(&self, code: u32) -> Result<u32, Failure> {
        // SAFETY: the job's handle is open and holds JOB_OBJECT_TERMINATE (its creator's handle has all access).
        if unsafe { TerminateJobObject(self.handle.raw(), code) } == 0 {
            return Err(failed("TerminateJobObject"));
        }
        let mut left = self.active()?;
        for _ in 0..100 {
            if left == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
            left = self.active()?;
        }
        Ok(left)
    }
}

/// Ends a job from another thread (the commit watcher's) while the `Job` it came from is borrowed, so the job's handle
/// stays open for as long as an `Ender` lives.
pub(crate) struct Ender<'a> {
    raw: windows_sys::Win32::Foundation::HANDLE,
    _job: PhantomData<&'a Job>,
}

// SAFETY: an `Ender` only ever passes its handle to TerminateJobObject, which any thread may call on an open job
// handle; the borrow of its `Job` keeps the handle open, and nothing here closes it.
unsafe impl Send for Ender<'_> {}

impl Job {
    /// A way to end this job from another thread, valid while `self` is borrowed.
    pub(crate) fn ender(&self) -> Ender<'_> {
        Ender { raw: self.handle.raw(), _job: PhantomData }
    }
}

impl Ender<'_> {
    /// Ends every process in the job with `code`, at once; the caller's own end (`Job::end`) still follows and waits.
    /// A failure is left to that end to find.
    pub(crate) fn end_now(&self, code: u32) {
        // SAFETY: `raw` is the job's open handle, kept open by the borrow of its `Job`; it holds JOB_OBJECT_TERMINATE.
        unsafe { TerminateJobObject(self.raw, code) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_job_reads_back_its_limits() {
        let job = Job::new(64).unwrap();
        let l = job.limits().unwrap();
        assert_eq!(l, Limits { flags: JOB_FLAGS, active_processes: 1, memory_bytes: 64 * MIB, ui: UI_ALL });
        assert_eq!(UI_ALL, 0xFF);
        assert_eq!(job.active().unwrap(), 0);
        assert_eq!(job.write_bytes().unwrap(), 0);
        assert_eq!(job.peak_mb().unwrap(), 0);
        assert_eq!(job.end(70).unwrap(), 0);
    }
}
