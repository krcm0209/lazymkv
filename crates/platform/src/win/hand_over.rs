//! A secret's way from the desktop app to a helper with the user's ordinary rights (the app's design, part 9.9). On
//! many PCs Windows stores nothing for a program with raised rights. So the app makes a pipe for the one value, starts
//! the helper, waits for a client, and sends the value only if that client is the program it started. What the two say
//! to each other is in `crate::hand_over`.
//!
//! This keeps the value from a program that waits for such a pipe. It can't keep it from one that reads the memory of
//! the user's other programs, which can also read Credential Manager's entries themselves.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::null_mut;
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId};
use windows_sys::Win32::System::Threading::{GetProcessId, TerminateProcess};

use super::pipe::{manual_event, pipe_stream, PIPE_BUFFER, PIPE_MODE};
use super::user_start::start_lowered;
use super::{own_token, wide, Descriptor, PipeConnector, PipeServer};
use crate::hand_over::{give, is_pipe_name, pipe_name, take};
use crate::security::secret_pipe_sddl;
use crate::{IpcStream, UserSpawn, UserStartError};

/// The longest that the whole exchange takes, from the start of the helper to its answer.
pub const LONGEST: Duration = Duration::from_secs(30);

/// Why a secret was not handed over. It never holds the secret.
#[derive(Debug)]
pub enum NotHandedOver {
    /// The helper did not start, or Windows gave no pipe for it.
    NotStarted(UserStartError),
    /// The helper gave no answer: it never came, ended, or took too long.
    NoAnswer,
    /// Another program was at the pipe before the helper. It got nothing.
    AnotherProgram,
    /// The helper's reason why it stored nothing.
    Refused(String),
}

/// Has `helper`, the full path of lazymkvctl.exe, store `value` as the secret `name`. It is started with the user's
/// ordinary rights and gets the value over a pipe of its own, never on its command line. This waits for the answer, at
/// most `LONGEST`, and the helper has ended after it. Def: the app's set-up, task 3. Use: the same, task 15.
pub fn hand_over(helper: &Path, name: &str, value: &str) -> Result<(), NotHandedOver> {
    let start = |pipe: &str| {
        let spawn = UserSpawn {
            program: helper.to_path_buf(),
            args: ["store-secret", name, pipe].map(String::from).to_vec(),
            env: Vec::new(),
            cwd: helper.parent().map(Path::to_path_buf).unwrap_or_default(),
        };
        start_lowered(&spawn, |_| Ok(())).map(|(process, ())| process)
    };
    hand_over_to(start, value, LONGEST)
}

/// `hand_over` to the program that `start` starts for the pipe it is told, within `limit`. `start` gives the process
/// with every right.
fn hand_over_to(
    start: impl FnOnce(&str) -> Result<OwnedHandle, UserStartError>,
    value: &str,
    limit: Duration,
) -> Result<(), NotHandedOver> {
    let no_pipe = |error| NotHandedOver::NotStarted(UserStartError::Os(error));
    let mut pipe = SecretPipe::new().map_err(no_pipe)?;
    let until = Instant::now() + limit;
    let helper = Helper(start(&pipe.name).map_err(NotHandedOver::NotStarted)?);
    // A helper that has ended ends the wait too.
    let left = until.saturating_duration_since(Instant::now()).as_millis() as u32;
    match PipeServer::connect(&pipe.handle, &pipe.event, helper.0.as_raw_handle(), left) {
        Ok(None) => {}
        Ok(Some(_)) | Err(_) => return Err(NotHandedOver::NoAnswer),
    }
    if !helper.is_at(&pipe.handle) {
        return Err(NotHandedOver::AnotherProgram);
    }
    let end = || {
        helper.end();
        disconnect(&pipe.handle);
    };
    match give_until(until, &mut pipe.stream, value, end) {
        Err(reason) if reason.is_empty() => Err(NotHandedOver::NoAnswer),
        given => given.map_err(NotHandedOver::Refused),
    }
}

/// `give`, with `end` called at `until` when there is no answer by then. `end` has to break the stream, so that this
/// returns. The thread that waits for `until` has ended when this returns.
fn give_until(until: Instant, stream: &mut IpcStream, value: &str, end: impl Fn() + Send) -> Result<(), String> {
    let (answered, waiting) = channel::<()>();
    let watch = move || {
        let left = until.saturating_duration_since(Instant::now());
        if waiting.recv_timeout(left) == Err(RecvTimeoutError::Timeout) {
            end();
        }
    };
    thread::scope(|scope| {
        // Without the thread there would be no limit, so nothing is sent then.
        thread::Builder::new().spawn_scoped(scope, watch).map_err(|_| String::new())?;
        let given = give(stream, value);
        drop(answered);
        given
    })
}

/// Breaks the pipe `handle`, whoever holds its other end: a read or a write that waits ends, and so does every later
/// one.
fn disconnect(handle: &OwnedHandle) {
    // SAFETY: `handle` is the open server end of a pipe, and the call takes nothing else.
    unsafe { DisconnectNamedPipe(handle.as_raw_handle()) };
}

/// The pipe for one value, with all that the exchange needs of Windows, made before the helper starts.
struct SecretPipe {
    name: String,
    /// The server's end. It waits for the client, and it can break the pipe while `stream` is in use.
    handle: OwnedHandle,
    /// What a client's coming sets.
    event: OwnedHandle,
    /// Reads and writes over a second handle of the same end.
    stream: IpcStream,
}

impl SecretPipe {
    /// A new pipe with a random name, which only the user's programs on this PC may open, and only one at a time.
    fn new() -> io::Result<SecretPipe> {
        let name = pipe_name(random()?);
        // `real_user_sid()` goes here once krcm0209/lazymkv#163 has brought it.
        let user = own_token()?.user_sid;
        let descriptor = Descriptor::from_sddl(&secret_pipe_sddl(&user))?;
        let attributes = descriptor.attributes();
        let named = wide(&name);
        // SAFETY: `named` is NUL-terminated and `attributes` points at `descriptor`; both outlive the call.
        let raw = unsafe {
            CreateNamedPipeW(
                named.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_MODE,
                1,
                PIPE_BUFFER,
                PIPE_BUFFER,
                0,
                &attributes,
            )
        };
        if raw == INVALID_HANDLE_VALUE || raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is the open pipe that CreateNamedPipeW just returned, which nothing else owns.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        let stream = pipe_stream(handle.try_clone()?)?;
        Ok(SecretPipe { name, handle, event: manual_event()?, stream })
    }
}

/// Sixteen random bytes from Windows, which nobody can foretell.
fn random() -> io::Result<[u8; 16]> {
    let mut bytes = [0; 16];
    // SAFETY: `bytes` has the length passed and outlives the call, which fills it; with this flag the algorithm has to
    // be null.
    let status = unsafe {
        BCryptGenRandom(null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG)
    };
    if status < 0 {
        return Err(io::Error::other(format!("Windows gave no random bytes ({status:#x})")));
    }
    Ok(bytes)
}

/// The process that was started. It ends with this value, so none is left behind, however the exchange went. Its handle
/// is held until then, so no other process gets its number.
struct Helper(OwnedHandle);

impl Helper {
    /// Whether this process, and no other, opened the client's end of `pipe`.
    fn is_at(&self, pipe: &OwnedHandle) -> bool {
        let mut client = 0;
        // SAFETY: `pipe` is the open server end of a pipe; the call writes the client's process number to `client`.
        let known = unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut client) } != 0;
        // SAFETY: the process handle is open, with every right, for the whole call.
        let own = unsafe { GetProcessId(self.0.as_raw_handle()) };
        known && own != 0 && client == own
    }

    /// Ends the process. One that has ended already stays as it is.
    fn end(&self) {
        // SAFETY: the process handle is open, with every right, for the whole call.
        unsafe { TerminateProcess(self.0.as_raw_handle(), 1) };
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.end();
    }
}

/// The helper's part of `hand_over`: opens `pipe`, takes the value from it once, gives it to `store`, and answers with
/// what that said. Err is why nothing was stored. A name that `pipe_name` does not make is refused before anything is
/// opened. The app can learn from the pipe who the helper is, and can't act in its name (`PipeConnector`).
/// Def: the app's set-up, task 3. Use: `lazymkvctl store-secret`.
pub fn take_over(pipe: &str, store: impl FnOnce(&str) -> Result<(), String>) -> Result<(), String> {
    if !is_pipe_name(pipe) {
        return Err("this is not a pipe of lazymkv's app".to_string());
    }
    let shut = |error: io::Error| format!("the app's pipe could not be opened: {error}");
    let handle = PipeConnector::new(pipe).open().map_err(|code| shut(io::Error::from_raw_os_error(code)))?;
    take(&mut pipe_stream(handle).map_err(shut)?, store)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};
    use std::os::windows::io::AsHandle;
    use std::process::{Child, Command, Stdio};

    use lazymkv_core::testsupport::Scratch;
    use windows_sys::Win32::Security::Authorization::SE_KERNEL_OBJECT;
    use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_READ, FILE_GENERIC_WRITE};

    use super::*;
    use crate::testutil::within;
    use crate::win::pipe::tests::{as_medium_integrity, file_mapped, labels_of};
    use crate::win::read_handle;

    /// How long something may take that comes at once. A hang is what it catches.
    const SOON: Duration = Duration::from_secs(10);
    const VALUE: &str = "made-up \"value\"\r\nü";
    /// The arguments that make this test program run only `helper_child`.
    const HELPER_ARGS: [&str; 4] = ["--exact", "win::hand_over::tests::helper_child", "--ignored", "--nocapture"];

    /// Sleeps until the process is ended.
    fn sleep() -> ! {
        loop {
            thread::sleep(Duration::from_secs(60));
        }
    }

    /// The helper that the tests start in place of lazymkvctl. `LAZYMKV_TEST_HELPER` says what it does: `store` writes
    /// the value to the end of the file, `refuse` gives a reason, `say-nothing` writes the value and never answers,
    /// `stay-away` never comes to the pipe, and any other word ends it at once.
    #[test]
    #[ignore = "the tests beside it start it"]
    fn helper_child() {
        let told = |name: &str| std::env::var(name).unwrap_or_default();
        let (mode, pipe, file) = (told("LAZYMKV_TEST_HELPER"), told("LAZYMKV_TEST_PIPE"), told("LAZYMKV_TEST_FILE"));
        let write = |value: &str| {
            let mut file = fs::OpenOptions::new().create(true).append(true).open(&file).unwrap();
            file.write_all(value.as_bytes()).unwrap();
        };
        match mode.as_str() {
            "store" => take_over(&pipe, |value| {
                write(value);
                Ok(())
            })
            .unwrap(),
            "refuse" => assert!(take_over(&pipe, |_| Err("a made-up reason".to_string())).is_err()),
            "say-nothing" => take_over(&pipe, |value| {
                write(value);
                sleep()
            })
            .unwrap(),
            "stay-away" => sleep(),
            _ => {}
        }
    }

    /// Starts `helper_child` as `mode` for `pipe`: the program, and its process's handle, as `start_lowered` gives one.
    fn helper(mode: &str, pipe: &str, file: &Path) -> (Child, OwnedHandle) {
        let child = Command::new(std::env::current_exe().unwrap())
            .args(HELPER_ARGS)
            .env("LAZYMKV_TEST_HELPER", mode)
            .env("LAZYMKV_TEST_PIPE", pipe)
            .env("LAZYMKV_TEST_FILE", file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let process = child.as_handle().try_clone_to_owned().unwrap();
        (child, process)
    }

    /// One exchange with a helper: what came of it, how long it took, the helper, and what the helper wrote.
    struct Ran {
        result: Result<(), NotHandedOver>,
        took: Duration,
        helper: Child,
        wrote: Option<String>,
    }

    /// Hands `VALUE` over to `helper_child` as `mode`.
    fn handed_over(mode: &str, limit: Duration) -> Ran {
        let scratch = Scratch::new("hand-over");
        let file = scratch.0.join("stored");
        let mut started = None;
        let begun = Instant::now();
        let start = |pipe: &str| {
            let (child, process) = helper(mode, pipe, &file);
            started = Some(child);
            Ok(process)
        };
        let result = hand_over_to(start, VALUE, limit);
        let took = begun.elapsed();
        Ran { result, took, helper: started.unwrap(), wrote: fs::read_to_string(&file).ok() }
    }

    /// Whether `helper` was ended with `Helper::end`'s code. By itself a test program ends with 0 or 101.
    fn was_ended(mut helper: Child) -> bool {
        within(SOON, move || helper.wait().unwrap()).code() == Some(1)
    }

    #[test]
    fn a_value_reaches_the_program_that_was_started() {
        let ran = handed_over("store", LONGEST);
        assert!(ran.result.is_ok(), "{:?}", ran.result);
        assert_eq!(ran.wrote.as_deref(), Some(VALUE));
    }

    #[test]
    fn the_reason_of_the_program_that_was_started_comes_back() {
        let ran = handed_over("refuse", LONGEST);
        let result = ran.result;
        assert!(matches!(&result, Err(NotHandedOver::Refused(why)) if why == "a made-up reason"), "{result:?}");
    }

    /// The other program is this one, which is at the pipe before the helper has started.
    #[test]
    fn another_program_gets_nothing() {
        let (mut stranger, mut started) = (None, None);
        let start = |pipe: &str| {
            stranger = Some(PipeConnector::new(pipe).open().unwrap());
            let (child, process) = helper("stay-away", pipe, Path::new(""));
            started = Some(child);
            Ok(process)
        };
        let result = hand_over_to(start, VALUE, LONGEST);
        assert!(matches!(result, Err(NotHandedOver::AnotherProgram)), "{result:?}");
        let mut stream = pipe_stream(stranger.unwrap()).unwrap();
        let got = within(SOON, move || {
            let mut got = Vec::new();
            stream.reader.read_to_end(&mut got).unwrap();
            got.len()
        });
        assert_eq!(got, 0);
        assert!(was_ended(started.unwrap()));
    }

    #[test]
    fn a_helper_that_never_comes() {
        let limit = Duration::from_secs(1);
        let ran = handed_over("stay-away", limit);
        assert!(matches!(ran.result, Err(NotHandedOver::NoAnswer)), "{:?}", ran.result);
        assert!(ran.took < limit + SOON, "{:?}", ran.took);
        assert!(was_ended(ran.helper));
    }

    #[test]
    fn a_helper_that_has_ended_is_not_waited_for() {
        let ran = handed_over("leave", SOON * 10);
        assert!(matches!(ran.result, Err(NotHandedOver::NoAnswer)), "{:?}", ran.result);
        assert!(ran.took < SOON * 5, "{:?}", ran.took);
    }

    #[test]
    fn a_helper_that_comes_and_says_nothing() {
        let limit = Duration::from_secs(5);
        let ran = handed_over("say-nothing", limit);
        assert!(matches!(ran.result, Err(NotHandedOver::NoAnswer)), "{:?}", ran.result);
        assert_eq!(ran.wrote.as_deref(), Some(VALUE), "it did not come within the limit");
        assert!(ran.took < limit + SOON, "{:?}", ran.took);
        assert!(was_ended(ran.helper));
    }

    /// Another program of the user can hold a copy of the helper's end. Then the pipe outlives the helper.
    #[test]
    fn the_limit_holds_while_the_other_end_stays_open() {
        let mut pipe = SecretPipe::new().unwrap();
        let _open = PipeConnector::new(&pipe.name).open().unwrap();
        let given = within(SOON, move || {
            let until = Instant::now() + Duration::from_millis(300);
            give_until(until, &mut pipe.stream, VALUE, || disconnect(&pipe.handle))
        });
        assert_eq!(given, Err(String::new()));
    }

    /// The label is the medium one, so a program with ordinary rights gets in, as the helper has to.
    #[test]
    fn only_the_user_may_open_the_pipe() {
        let pipe = SecretPipe::new().unwrap();
        let list = read_handle(pipe.handle.as_raw_handle(), SE_KERNEL_OBJECT).unwrap();
        let entries: Vec<(u8, &str, u32)> =
            list.entries.iter().map(|entry| (entry.kind, entry.sid.as_str(), file_mapped(entry.mask))).collect();
        let user = own_token().unwrap().user_sid;
        assert_eq!(entries, [(0, user.as_str(), FILE_GENERIC_READ | FILE_GENERIC_WRITE)]);
        assert!(list.protected);
        // S-1-16-8192 is the medium level; 3 refuses a lower one to read (2) and to write (1).
        assert_eq!(labels_of(&pipe.handle), [("S-1-16-8192".to_string(), 3)]);
        let name = pipe.name.clone();
        let ordinary = thread::spawn(move || as_medium_integrity(|| PipeConnector::new(&name).open().err()));
        assert_eq!(ordinary.join().unwrap(), None);
    }

    #[test]
    fn take_over_opens_no_pipe_of_another_name() {
        for other in [r"\\.\pipe\lazymkv", r"\\homeserver\pipe\lazymkv-secret-00000000000000000000000000000000", "x"] {
            let taken = take_over(other, |_| panic!("something was stored"));
            assert_eq!(taken, Err("this is not a pipe of lazymkv's app".to_string()), "{other}");
        }
    }
}
