//! The contained program's process, made suspended: in the container with no capability and of the less-privileged
//! kind, in its job, with the child-process ban and the three mitigations, with no console, with exactly its three
//! standard handles, the environment built from nothing, its own desktop and its working folder. Nothing of it runs
//! until `Suspended::resume`, which the caller calls only after `check::all` passed.

use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    DuplicateHandle, ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER,
    HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, ResumeThread, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, DETACHED_PROCESS, EXTENDED_STARTUPINFO_PRESENT,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, STARTF_USESTDHANDLES,
    STARTUPINFOEXW,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_APPEND_DATA, FILE_GENERIC_READ, SYNCHRONIZE};
use windows_sys::Win32::System::WindowsProgramming::PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;

use super::job::Job;
use super::sid::Sid;
use super::token::Token;
use super::{failed, last_error, this_process, wide, Handle};
use crate::line::{Failure, EXIT_SETUP};

/// The three standard handles of the program: the null device in, and the handles on `stdout.txt` out. The launcher's
/// own handles stay not inheritable; `start_suspended` copies each, inheritable, for the call only, and the copies are
/// narrowed whatever the caller's handles allow: the program's input can only read (`FILE_GENERIC_READ`), and its
/// output and error can only append and wait (`FILE_APPEND_DATA | SYNCHRONIZE`: no read, no write before the end).
/// The caller's handles must hold at least those rights, or the copy fails.
pub(crate) struct Std<'a> {
    pub(crate) input: &'a Handle,
    pub(crate) output: &'a Handle,
    pub(crate) error: &'a Handle,
}

/// Everything one start needs, and nothing global.
pub(crate) struct Spec<'a> {
    /// The program's path, `X:\...\name.exe`, as the arguments' rules checked it.
    pub(crate) program: &'a str,
    /// The command line, from `env::command_line`, ending in one zero.
    pub(crate) command_line: &'a [u16],
    /// The environment block, from `env::block`, ending in two zeros.
    pub(crate) environment: &'a [u16],
    /// The working folder (the session folder).
    pub(crate) folder: &'a str,
    pub(crate) token: &'a Token,
    pub(crate) container: &'a Sid,
    pub(crate) job: &'a Job,
    /// The desktop, `station\desktop` (`station::Station::desktop_name`). None for the set-up's held process, which
    /// never runs, and in the test build that leaves the station out.
    pub(crate) desktop: Option<&'a str>,
    /// The three standard handles. None for the set-up's held process: no handle is inherited at all.
    pub(crate) std: Option<Std<'a>>,
    /// The launcher's handles the program must never get (the disc and session folders): each is read back as not
    /// inheritable before the start. The test build that leaves the handle list out makes them inheritable instead.
    pub(crate) kept: &'a [&'a Handle],
}

/// One entry of the attribute list: its number, its value (in memory of its own, which stays where it is until the
/// list is deleted), and the call word of its failure.
struct Attr {
    id: u32,
    value: Vec<u64>,
    size: usize,
    call: &'static str,
}

fn attr<T: Copy>(id: u32, value: T, call: &'static str) -> Attr {
    let mut words = vec![0u64; size_of::<T>().div_ceil(8)];
    // SAFETY: `words` holds at least size_of::<T>() bytes, aligned to 8, which suffices for every value put here (a
    // number, an array of handles, a structure of pointers and numbers).
    unsafe { std::ptr::write(words.as_mut_ptr().cast::<T>(), value) };
    Attr { id, value: words, size: size_of::<T>(), call }
}

/// The container: no capability. Its token is made by Windows from the restricted token.
#[cfg(not(lazymkv_menu_launch_leaves_out = "container"))]
fn container_attr(attrs: &mut Vec<Attr>, container: &Sid) {
    use windows_sys::Win32::Security::SECURITY_CAPABILITIES;
    use windows_sys::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES;
    let sc = SECURITY_CAPABILITIES {
        AppContainerSid: container.as_psid(),
        Capabilities: null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    attrs.push(attr(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, sc, "UpdateProcThreadAttribute_container"));
}

/// The test build that leaves the container out: the program runs as the restricted token alone.
#[cfg(lazymkv_menu_launch_leaves_out = "container")]
fn container_attr(_attrs: &mut Vec<Attr>, _container: &Sid) {}

/// The job, joined at creation (there is no moment outside it).
#[cfg(not(lazymkv_menu_launch_leaves_out = "job"))]
fn job_attr(attrs: &mut Vec<Attr>, job: &Job) {
    use windows_sys::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_JOB_LIST;
    attrs.push(attr(PROC_THREAD_ATTRIBUTE_JOB_LIST, [job.raw()], "UpdateProcThreadAttribute_job"));
}

/// The test build that leaves the job out.
#[cfg(lazymkv_menu_launch_leaves_out = "job")]
fn job_attr(_attrs: &mut Vec<Attr>, _job: &Job) {}

/// The handle list: exactly the three standard handles are inherited. First every handle the program must never get
/// is read back as not inheritable.
#[cfg(not(lazymkv_menu_launch_leaves_out = "handles"))]
fn handle_list(attrs: &mut Vec<Attr>, std: [HANDLE; 3], kept: &[&Handle]) -> Result<(), Failure> {
    use windows_sys::Win32::Foundation::{GetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_HANDLE_LIST;
    for h in kept {
        let mut flags = 0u32;
        // SAFETY: `h` is an open handle; the call writes its flags to `flags`.
        if unsafe { GetHandleInformation(h.raw(), &mut flags) } == 0 {
            return Err(failed("GetHandleInformation"));
        }
        if flags & HANDLE_FLAG_INHERIT != 0 {
            return Err(Failure { call: "handle_inheritable", error: flags });
        }
    }
    attrs.push(attr(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, std, "UpdateProcThreadAttribute_handles"));
    Ok(())
}

/// The test build that leaves the handle list out: the program inherits every inheritable handle, and the two folder
/// handles are made inheritable, so that a probe can show the leak.
#[cfg(lazymkv_menu_launch_leaves_out = "handles")]
fn handle_list(_attrs: &mut Vec<Attr>, _std: [HANDLE; 3], kept: &[&Handle]) -> Result<(), Failure> {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    for h in kept {
        // SAFETY: `h` is an open handle; the call sets its inherit flag.
        if unsafe { SetHandleInformation(h.raw(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
            return Err(failed("SetHandleInformation"));
        }
    }
    Ok(())
}

/// The less-privileged kind: the token goes without the all-application-packages group.
#[cfg(not(lazymkv_menu_launch_leaves_out = "lpac"))]
fn lpac_attr(attrs: &mut Vec<Attr>) {
    use windows_sys::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY;
    use windows_sys::Win32::System::WindowsProgramming::PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
    let id = PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY;
    attrs.push(attr(id, PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT, "UpdateProcThreadAttribute_lpac"));
}

/// The test build that keeps the all-application-packages group.
#[cfg(lazymkv_menu_launch_leaves_out = "lpac")]
fn lpac_attr(_attrs: &mut Vec<Attr>) {}

/// The three mitigations, always on: extension points disabled, no image from a remote place, no image of a low
/// label. Their bits are those of Microsoft's winnt.h, which windows-sys 0.61.2 does not declare:
/// `PROCESS_CREATION_MITIGATION_POLICY_EXTENSION_POINT_DISABLE_ALWAYS_ON` = 1 << 32,
/// `PROCESS_CREATION_MITIGATION_POLICY_IMAGE_LOAD_NO_REMOTE_ALWAYS_ON` = 1 << 52,
/// `PROCESS_CREATION_MITIGATION_POLICY_IMAGE_LOAD_NO_LOW_LABEL_ALWAYS_ON` = 1 << 56.
#[cfg(not(lazymkv_menu_launch_leaves_out = "mitigations"))]
fn mitigation_attr(attrs: &mut Vec<Attr>) {
    use windows_sys::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY;
    let bits: u64 = (1 << 32) | (1 << 52) | (1 << 56);
    attrs.push(attr(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, bits, "UpdateProcThreadAttribute_mitigation"));
}

/// The test build that leaves the mitigations out.
#[cfg(lazymkv_menu_launch_leaves_out = "mitigations")]
fn mitigation_attr(_attrs: &mut Vec<Attr>) {}

/// An initialised attribute list, deleted when dropped.
struct List {
    words: Vec<u64>,
}

impl List {
    fn ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.words.as_mut_ptr().cast()
    }
}

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: the list was initialised (a `List` exists only then) and is deleted once, here; every value it
        // points at is owned by the caller's `Attr`s, which outlive it.
        unsafe { DeleteProcThreadAttributeList(self.ptr()) };
    }
}

/// What the program's input copy may do: read the null device.
const INPUT_ACCESS: u32 = FILE_GENERIC_READ;
/// What the program's output and error copies may do: append, and wait on the file. No read, no overwrite.
const OUTPUT_ACCESS: u32 = FILE_APPEND_DATA | SYNCHRONIZE;

/// A copy of `h` with exactly `access`, which the program inherits; closed by the launcher right after the call.
fn inheritable(h: &Handle, access: u32) -> Result<Handle, Failure> {
    let mut out: HANDLE = null_mut();
    let me = this_process();
    // SAFETY: both process handles are this process's pseudo-handle; `h` is open; with no options the copy gets
    // exactly `access` (never more than `h` holds: more fails), is inheritable, and is written to `out`, owned below.
    let ok = unsafe { DuplicateHandle(me, h.raw(), me, &mut out, access, 1, 0) };
    if ok == 0 {
        return Err(failed("DuplicateHandle"));
    }
    // SAFETY: DuplicateHandle succeeded, so `out` is a new handle nothing else owns.
    unsafe { Handle::adopt(out) }.ok_or(Failure { call: "DuplicateHandle", error: 0 })
}

/// A contained process, made and not yet run. Dropped without `resume`, it is ended.
#[derive(Debug)]
pub(crate) struct Suspended {
    process: Handle,
    thread: Handle,
    logon: Option<Sid>,
    resumed: bool,
}

/// Makes the process of `spec`, suspended. A failure makes nothing that outlives the call.
pub(crate) fn start_suspended(spec: &Spec) -> Result<Suspended, Failure> {
    if spec.command_line.last() != Some(&0) {
        return Err(Failure { call: "command_line", error: ERROR_INVALID_PARAMETER });
    }
    if spec.environment.len() < 2 || spec.environment[spec.environment.len() - 2..] != [0, 0] {
        return Err(Failure { call: "environment", error: ERROR_INVALID_PARAMETER });
    }
    let copies = match &spec.std {
        Some(s) => Some([
            inheritable(s.input, INPUT_ACCESS)?,
            inheritable(s.output, OUTPUT_ACCESS)?,
            inheritable(s.error, OUTPUT_ACCESS)?,
        ]),
        None => None,
    };
    let mut attrs = Vec::new();
    if let Some(c) = &copies {
        handle_list(&mut attrs, [c[0].raw(), c[1].raw(), c[2].raw()], spec.kept)?;
    }
    container_attr(&mut attrs, spec.container);
    job_attr(&mut attrs, spec.job);
    let child = PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;
    attrs.push(attr(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, child, "UpdateProcThreadAttribute_child"));
    lpac_attr(&mut attrs);
    mitigation_attr(&mut attrs);

    let count = attrs.len() as u32;
    let mut size = 0usize;
    // SAFETY: with no list, the call writes only the size a list of `count` entries needs to `size`; it must fail.
    if unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) } != 0 {
        return Err(Failure { call: "InitializeProcThreadAttributeList_size", error: 0 });
    }
    let error = last_error();
    if error != ERROR_INSUFFICIENT_BUFFER || size == 0 {
        return Err(Failure { call: "InitializeProcThreadAttributeList_size", error });
    }
    let mut words = vec![0u64; size.div_ceil(8)];
    // SAFETY: `words` holds at least `size` bytes, aligned to 8; the call initialises a list of `count` entries in it.
    if unsafe { InitializeProcThreadAttributeList(words.as_mut_ptr().cast(), count, 0, &mut size) } == 0 {
        return Err(failed("InitializeProcThreadAttributeList"));
    }
    let mut list = List { words };
    for a in &attrs {
        let value = a.value.as_ptr().cast();
        // SAFETY: `list` is initialised for `count` entries and this is one of them; `value` points at `a.size`
        // bytes owned by `attrs`, which outlives the list (Windows keeps the pointer until the list is deleted).
        if unsafe { UpdateProcThreadAttribute(list.ptr(), 0, a.id as usize, value, a.size, null_mut(), null()) } == 0 {
            return Err(failed(a.call));
        }
    }

    let mut si = STARTUPINFOEXW::default();
    si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    if let Some(c) = &copies {
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = c[0].raw();
        si.StartupInfo.hStdOutput = c[1].raw();
        si.StartupInfo.hStdError = c[2].raw();
    }
    let mut desktop = spec.desktop.map(wide);
    si.StartupInfo.lpDesktop = desktop.as_mut().map_or(null_mut(), |d| d.as_mut_ptr());
    si.lpAttributeList = list.ptr();
    let program = wide(spec.program);
    let folder = wide(spec.folder);
    let mut command_line = spec.command_line.to_vec();
    let flags = CREATE_SUSPENDED | EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | DETACHED_PROCESS;
    let inherit = i32::from(copies.is_some());
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: the token is a primary token with TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE and TOKEN_QUERY (a restricted
    // copy of this process's own); `program`, `folder`, `desktop` and the environment are NUL-terminated (the
    // environment twice, checked above) and outlive the call; `command_line` is a writable copy ending in a zero; no
    // process or thread attributes are given, so neither handle is inheritable; `si` is a STARTUPINFOEXW whose `cb`
    // says so, and its list and every value the list points at outlive the call; the call writes `pi`.
    let made = unsafe {
        CreateProcessAsUserW(
            spec.token.raw(),
            program.as_ptr(),
            command_line.as_mut_ptr(),
            null(),
            null(),
            inherit,
            flags,
            spec.environment.as_ptr().cast(),
            folder.as_ptr(),
            &si.StartupInfo,
            &mut pi,
        )
    };
    if made == 0 {
        return Err(failed("CreateProcessAsUserW"));
    }
    // SAFETY: CreateProcessAsUserW succeeded, so the process handle is new and nothing else owns it.
    let process = unsafe { Handle::adopt(pi.hProcess) };
    // SAFETY: as above, for the thread's handle.
    let thread = unsafe { Handle::adopt(pi.hThread) };
    let (process, thread) = match (process, thread) {
        (Some(p), Some(t)) => (p, t),
        (Some(p), None) => {
            // SAFETY: `p` is the new process's open handle (all access); the process has run nothing and is ended
            // before its handle closes.
            unsafe { TerminateProcess(p.raw(), EXIT_SETUP as u32) };
            return Err(Failure { call: "CreateProcessAsUserW", error: 0 });
        }
        // No process handle: nothing here can end it; its job (killed when its handle closes) does.
        (None, _) => return Err(Failure { call: "CreateProcessAsUserW", error: 0 }),
    };
    drop(list);
    drop(copies);
    Ok(Suspended { process, thread, logon: spec.token.logon().cloned(), resumed: false })
}

impl Suspended {
    pub(crate) fn process(&self) -> &Handle {
        &self.process
    }

    /// The caller's logon group its token was made from (the check reads it back as deny-only).
    pub(crate) fn logon(&self) -> Option<&Sid> {
        self.logon.as_ref()
    }

    /// Lets the program run. The caller calls it only after `check::all` passed.
    pub(crate) fn resume(&mut self) -> Result<(), Failure> {
        // SAFETY: the thread handle is open and holds THREAD_SUSPEND_RESUME (the creator's handle has all access).
        if unsafe { ResumeThread(self.thread.raw()) } == u32::MAX {
            return Err(failed("ResumeThread"));
        }
        self.resumed = true;
        Ok(())
    }

    /// Waits at most `ms` milliseconds for the process to end; true when it has.
    pub(crate) fn wait(&self, ms: u32) -> Result<bool, Failure> {
        // SAFETY: the process handle is open and holds SYNCHRONIZE.
        match unsafe { WaitForSingleObject(self.process.raw(), ms) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(failed("WaitForSingleObject")),
        }
    }

    /// The process's exit code (259, STILL_ACTIVE, while it runs).
    pub(crate) fn exit_code(&self) -> Result<u32, Failure> {
        let mut code = 0u32;
        // SAFETY: the process handle is open and holds PROCESS_QUERY_LIMITED_INFORMATION; the call writes `code`.
        if unsafe { GetExitCodeProcess(self.process.raw(), &mut code) } == 0 {
            return Err(failed("GetExitCodeProcess"));
        }
        Ok(code)
    }

    /// Ends the process itself with `code` (for one outside a job, or one the job's end has not reached yet) and
    /// waits for it at most ten seconds. A process already ending refuses with access denied: no failure when it
    /// ends within those ten seconds.
    pub(crate) fn end(&self, code: u32) -> Result<(), Failure> {
        if !self.wait(0)? {
            // SAFETY: the process handle is open and holds PROCESS_TERMINATE.
            if unsafe { TerminateProcess(self.process.raw(), code) } == 0 {
                let error = last_error();
                if !(error == ERROR_ACCESS_DENIED && self.wait(10_000)?) {
                    return Err(Failure { call: "TerminateProcess", error });
                }
            }
        }
        if !self.wait(10_000)? {
            return Err(Failure { call: "WaitForSingleObject_end", error: WAIT_TIMEOUT });
        }
        Ok(())
    }
}

impl Drop for Suspended {
    fn drop(&mut self) {
        if !self.resumed {
            // SAFETY: the process handle is open; a process that never ran is ended before its handle closes. A
            // failure leaves the job (killed when its handle closes) to end it.
            unsafe { TerminateProcess(self.process.raw(), EXIT_SETUP as u32) };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::windows::io::IntoRawHandle;

    use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};

    use super::*;
    use crate::win::scratch::Scratch;

    /// A handle of the launcher's own on `path`, with read and write access.
    fn read_write(path: &std::path::Path) -> Handle {
        let f = std::fs::OpenOptions::new().read(true).write(true).open(path).unwrap();
        // SAFETY: `into_raw_handle` gives up the file's handle, which the new `Handle` alone then owns.
        unsafe { Handle::adopt(f.into_raw_handle() as HANDLE) }.unwrap()
    }

    fn write(h: &Handle, bytes: &[u8]) -> Result<u32, u32> {
        let mut done = 0u32;
        // SAFETY: `h` is open; `bytes` holds the length passed; the call writes the count to `done`.
        let ok = unsafe { WriteFile(h.raw(), bytes.as_ptr(), bytes.len() as u32, &mut done, null_mut()) };
        if ok == 0 { Err(last_error()) } else { Ok(done) }
    }

    fn read(h: &Handle) -> Result<u32, u32> {
        let mut buf = [0u8; 16];
        let mut done = 0u32;
        // SAFETY: `h` is open; `buf` holds the length passed; the call writes the count to `done`.
        let ok = unsafe { ReadFile(h.raw(), buf.as_mut_ptr(), buf.len() as u32, &mut done, null_mut()) };
        if ok == 0 { Err(last_error()) } else { Ok(done) }
    }

    /// Review Focus 3: an argument with a space, a quote, a trailing backslash, an empty one and backslashes before
    /// a quote reach the program unchanged, as Windows' own parser reads the command line back.
    #[test]
    fn the_command_line_reads_back() {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

        let rest: Vec<String> =
            ["a b", "c\"d", "e\\", "", "f\\\\\"g", "plain"].iter().map(|s| s.to_string()).collect();
        let program = r"X:\made up\x y\prog.exe";
        let line = crate::env::command_line(program, &rest);
        let mut count = 0i32;
        // SAFETY: `line` ends in a zero and outlives the call; the call writes the count to `count` and returns an
        // array it allocated with LocalAlloc, freed below.
        let argv = unsafe { CommandLineToArgvW(line.as_ptr(), &mut count) };
        assert!(!argv.is_null(), "CommandLineToArgvW failed: {}", last_error());
        let mut got = Vec::new();
        for i in 0..count as usize {
            // SAFETY: the array holds `count` pointers, each to a string ending in a zero.
            let p = unsafe { *argv.add(i) };
            let mut n = 0usize;
            // SAFETY: each read stays at or before the string's zero.
            while unsafe { *p.add(n) } != 0 {
                n += 1;
            }
            // SAFETY: `p` holds `n` units before its zero (counted above).
            got.push(String::from_utf16(unsafe { std::slice::from_raw_parts(p, n) }).unwrap());
        }
        // SAFETY: `argv` was allocated by the call as one block with LocalAlloc and is freed once, here.
        unsafe { LocalFree(argv.cast()) };
        let mut want = vec![program.to_string()];
        want.extend(rest);
        assert_eq!(got, want);
    }

    #[test]
    fn the_programs_copies_can_only_append_or_only_read() {
        let s = Scratch::new("copies");
        let path = s.at("stdout.txt");
        std::fs::write(&path, b"abc").unwrap();
        let own = read_write(&path);
        let out = inheritable(&own, OUTPUT_ACCESS).unwrap();
        // The copy's file position is the start, yet the write goes to the end: an append-only handle cannot write
        // anywhere else.
        assert_eq!(write(&out, b"xy"), Ok(2));
        assert_eq!(read(&out), Err(ERROR_ACCESS_DENIED));
        drop(out);
        assert_eq!(std::fs::read(&path).unwrap(), b"abcxy");
        let input = inheritable(&own, INPUT_ACCESS).unwrap();
        assert_eq!(write(&input, b"z"), Err(ERROR_ACCESS_DENIED));
        assert!(read(&input).is_ok());
        drop(input);
        drop(own);
        assert_eq!(std::fs::read(&path).unwrap(), b"abcxy");
    }
}
