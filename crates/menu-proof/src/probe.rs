//! The probe: one verb, one try, one line. Each run tries one thing that a containment may allow or refuse and prints
//!
//! ```text
//! PROBE <verb> ok|refused|error <code> [n=N] [key=value ...]
//! ```
//!
//! and exits 0 (ok), 3 (refused), 4 (error) or 2 (a usage mistake, `PROBE <verb> usage 0`; `PROBE ? usage 0` for no
//! verb or an unknown one). `refused` means the call under test itself was refused: access denied (5), for a socket
//! call its own refusal (10013), for a child process the child-process ban (367). Any other failure is `error <code>`,
//! and a failure of a step before or after the call under test is `error <code> q=<step>` (for a socket verb `start`,
//! `lookup` or `socket`). Where the call under test already did what the containment must prevent (an answer came
//! back), the answer is `ok` and a later step's failure is only a field, `q=<step>`. The `ok` of `shellexec` means only
//! that the shell said yes, which promises no program: its fields tell whether one started. The `ok` of `clear` names
//! the way that removed the folder (`x=`), and every answer of `clear` names each way that failed with its code
//! (`<way>=<code>`). The probe never prints what it read, only counts. `echo` prints its arguments, one a line, and no
//! `PROBE` line.
//!
//! This part reads the arguments, checks them and prints the line; it makes no Windows call. The verbs' calls are in
//! `crate::win`. On a system that is not Windows every verb but `echo` answers `PROBE <verb> error 0 q=not_windows`.

use std::ffi::{OsStr, OsString};
use std::io::Write;

/// The exit codes.
pub(crate) const EXIT_OK: i32 = 0;
pub(crate) const EXIT_USAGE: i32 = 2;
pub(crate) const EXIT_REFUSED: i32 = 3;
pub(crate) const EXIT_ERROR: i32 = 4;

/// Access denied (`ERROR_ACCESS_DENIED`).
pub(crate) const ACCESS_DENIED: u32 = 5;
/// A socket call's own refusal (`WSAEACCES`).
pub(crate) const SOCKET_ACCESS: u32 = 10013;
/// The child-process ban's refusal (`ERROR_CHILD_PROCESS_BLOCKED`).
#[cfg(any(windows, test))]
pub(crate) const CHILD_BLOCKED: u32 = 367;

/// The probe's own file name, which `spawn` starts with `spin 0` (as the trial's started its own with it).
pub(crate) const PROBE_NAME: &str = "lazymkv-menu-probe.exe";

/// The longest path some verbs take, in UTF-16 units: the trial's buffers of `MAX_PATH * 4` units, kept so that a path
/// the trial refused as a usage mistake is refused here too.
const PATH_UNITS: usize = 260 * 4;

/// The status word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    #[cfg(any(windows, test))]
    Ok,
    Refused,
    Error,
    Usage,
}

/// One verb's answer: everything of the line but `PROBE <verb>`. (The answers only the Windows verbs give are built
/// on Windows and in the tests alone.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    status: Status,
    code: u32,
    /// The code in hexadecimal, `0x%08x` (a COM step's HRESULT), instead of decimal.
    hex: bool,
    n: Option<i64>,
    extra: String,
}

impl Report {
    fn new(status: Status, code: u32, n: Option<i64>, extra: String) -> Report {
        Report { status, code, hex: false, n, extra }
    }

    /// The call worked; `n` the count, if the verb has one.
    #[cfg(any(windows, test))]
    pub(crate) fn ok(n: Option<i64>) -> Report {
        Report::new(Status::Ok, 0, n, String::new())
    }

    /// The call worked, with `key=value` fields after the count.
    #[cfg(any(windows, test))]
    pub(crate) fn ok_with(n: Option<i64>, extra: String) -> Report {
        Report::new(Status::Ok, 0, n, extra)
    }

    /// The call under test failed with `code`: refused for access denied, else an error.
    pub(crate) fn fail(code: u32) -> Report {
        Report::judged(code, false, None, String::new())
    }

    /// As `fail`, with the count reached when it stopped.
    #[cfg(any(windows, test))]
    pub(crate) fn fail_n(code: u32, n: i64) -> Report {
        Report::judged(code, false, Some(n), String::new())
    }

    /// As `fail`, with `key=value` fields (the token's failures name their query this way, and may read refused).
    #[cfg(any(windows, test))]
    pub(crate) fn fail_with(code: u32, extra: String) -> Report {
        Report::judged(code, false, None, extra)
    }

    /// A socket call under test failed with `code`: refused for access denied or the socket's own refusal.
    #[cfg(any(windows, test))]
    pub(crate) fn socket_fail(code: u32) -> Report {
        Report::judged(code, true, None, String::new())
    }

    fn judged(code: u32, socket: bool, n: Option<i64>, extra: String) -> Report {
        let refused = code == ACCESS_DENIED || (socket && code == SOCKET_ACCESS);
        Report::new(if refused { Status::Refused } else { Status::Error }, code, n, extra)
    }

    /// Refused, whatever the number (the child-process ban's own 367, and `shellexec`'s 5 or 367).
    #[cfg(any(windows, test))]
    pub(crate) fn refused(code: u32) -> Report {
        Report::new(Status::Refused, code, None, String::new())
    }

    /// The same answer with one more `key=value` field at its end.
    #[cfg(any(windows, test))]
    pub(crate) fn and(mut self, field: &str) -> Report {
        if !self.extra.is_empty() {
            self.extra.push(' ');
        }
        self.extra.push_str(field);
        self
    }

    /// An error, whatever the number: a child's exit code, or a step that is not the call under test and has no name.
    #[cfg(any(windows, test))]
    pub(crate) fn error_only(code: u32) -> Report {
        Report::new(Status::Error, code, None, String::new())
    }

    /// A step before or after the call under test failed: `error <code> q=<step>`, never refused.
    pub(crate) fn step(code: u32, step: &str) -> Report {
        Report::new(Status::Error, code, None, format!("q={step}"))
    }

    /// A COM step failed: `error 0x<hresult> q=<step>`.
    #[cfg(any(windows, test))]
    pub(crate) fn com(hr: u32, step: &str) -> Report {
        Report { hex: true, ..Report::step(hr, step) }
    }

    /// A usage mistake.
    pub(crate) fn usage() -> Report {
        Report::new(Status::Usage, 0, None, String::new())
    }

    /// The exit code that goes with the line.
    pub(crate) fn exit_code(&self) -> i32 {
        match self.status {
            #[cfg(any(windows, test))]
            Status::Ok => EXIT_OK,
            Status::Refused => EXIT_REFUSED,
            Status::Error => EXIT_ERROR,
            Status::Usage => EXIT_USAGE,
        }
    }

    /// The whole line, ending in a newline.
    pub(crate) fn line(&self, verb: &str) -> String {
        let status = match self.status {
            #[cfg(any(windows, test))]
            Status::Ok => "ok",
            Status::Refused => "refused",
            Status::Error => "error",
            Status::Usage => "usage",
        };
        let mut line = if self.hex {
            format!("PROBE {verb} {status} 0x{:08x}", self.code)
        } else {
            format!("PROBE {verb} {status} {}", self.code)
        };
        if let Some(n) = self.n {
            line.push_str(&format!(" n={n}"));
        }
        if !self.extra.is_empty() {
            line.push(' ');
            line.push_str(&self.extra);
        }
        line.push('\n');
        line
    }
}

/// A path or a name as Windows takes it: UTF-16 units, without the terminating NUL.
pub(crate) type Wide = Vec<u16>;

/// The registry's two roots a key may start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hive {
    CurrentUser,
    LocalMachine,
}

/// The two brokers `com` reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Broker {
    Wmi,
    Sched,
}

/// Which process `openproc` opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Parent,
    Id(u32),
}

/// What `make` makes, by the access list it gives: a file for the first three, a folder with one file in it for the
/// last two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Made {
    /// A file that every restricted package may read too.
    Packages,
    /// A file whose entry for the container is of the object kind.
    Object,
    /// A file without any list.
    NoList,
    /// A folder that the user may not list.
    Deny,
    /// A folder that the user may not list and whose owner's own rights are taken away.
    Ownerless,
}

/// Whom an entry of a made access list names.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Who {
    /// The user of the program's own token.
    User,
    /// The container of the program's own token; a program that is in none leaves the entry out.
    Container,
    /// All restricted packages, `S-1-15-2-2`.
    RestrictedPackages,
    /// The owner's own rights, `S-1-3-4`: with an entry for them the owner has these and not the ones every owner has.
    OwnerRights,
}

/// The kind of an entry.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entry {
    Allowed,
    Denied,
    /// Allowed, written as an entry for an object's type that names no type.
    AllowedObject,
}

/// The rights of the made lists: every right to a file or a folder, to read, to list a folder, and to add a file to a
/// folder, pass through it and read its attributes. (`crate::win::files` holds them against Windows' own names.)
#[cfg(any(windows, test))]
pub(crate) const ALL_RIGHTS: u32 = 0x001F_01FF;
#[cfg(any(windows, test))]
pub(crate) const READ_RIGHTS: u32 = 0x0012_0089;
#[cfg(any(windows, test))]
pub(crate) const LIST_RIGHT: u32 = 0x0001;
#[cfg(any(windows, test))]
pub(crate) const ADD_RIGHTS: u32 = 0x00A2;

/// The list of a file that its maker may do anything with, run it too: the user and the container, every right.
#[cfg(any(windows, test))]
pub(crate) const OWN_LIST: &[(Entry, Who, u32)] =
    &[(Entry::Allowed, Who::User, ALL_RIGHTS), (Entry::Allowed, Who::Container, ALL_RIGHTS)];

#[cfg(any(windows, test))]
impl Made {
    /// A folder is made, not a file.
    pub(crate) fn folder(self) -> bool {
        matches!(self, Made::Deny | Made::Ownerless)
    }

    /// The access list's entries, in their order; None for no list at all. Windows asks a contained program for a
    /// right of the user's and one of the container's, so each list names both.
    pub(crate) fn list(self) -> Option<&'static [(Entry, Who, u32)]> {
        Some(match self {
            Made::Packages => &[
                (Entry::Allowed, Who::User, ALL_RIGHTS),
                (Entry::Allowed, Who::Container, ALL_RIGHTS),
                (Entry::Allowed, Who::RestrictedPackages, READ_RIGHTS),
            ],
            Made::Object => {
                &[(Entry::Allowed, Who::User, ALL_RIGHTS), (Entry::AllowedObject, Who::Container, ALL_RIGHTS)]
            }
            Made::NoList => return None,
            Made::Deny => &[
                (Entry::Denied, Who::User, LIST_RIGHT),
                (Entry::Allowed, Who::User, ALL_RIGHTS),
                (Entry::Allowed, Who::Container, ALL_RIGHTS),
            ],
            Made::Ownerless => &[
                (Entry::Denied, Who::User, LIST_RIGHT),
                (Entry::Allowed, Who::OwnerRights, READ_RIGHTS),
                (Entry::Allowed, Who::User, ADD_RIGHTS),
                (Entry::Allowed, Who::Container, ALL_RIGHTS),
            ],
        })
    }
}

/// The four ways of `clear`, in the order they are tried. Each meets the folder as the way before left it: a `List`
/// that failed only at the removal has set the list back already, so the word of a later way does not say that the
/// folder still had the list it was made with.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// An ordinary removal, which reads what is in the folder first.
    Plain,
    /// The folder's list set back to the inherited one, then an ordinary removal.
    List,
    /// The file deleted by its name, then the emptied folder. The folder's own list need not allow it: the right to
    /// delete what is in the folder above is enough.
    Named,
    /// The ownership taken with a raised program's privilege, then as `List`, the list opened with another one.
    Raised,
}

/// Why a way of `clear` did not remove the folder.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stop {
    /// It failed with this code: the next way is tried.
    Next(u32),
    /// What is at the path is not a folder that `clear` may touch: no other way is tried, and this is the answer.
    End(Report),
}

/// The answer of `clear`: `ok 0 x=<way>` for the first way that worked, else the last code; then `<way>=<code>` for
/// each way that failed. The last way is tried only when the program is raised.
#[cfg(any(windows, test))]
pub(crate) fn cleared(raised: bool, mut try_way: impl FnMut(Way) -> Result<(), Stop>) -> Report {
    let (mut last, mut failed) = (0, Vec::new());
    let and_failed = |report: Report, failed: &[String]| failed.iter().fold(report, |r, field| r.and(field));
    for (way, word) in [(Way::Plain, "plain"), (Way::List, "list"), (Way::Named, "named"), (Way::Raised, "raised")] {
        if way == Way::Raised && !raised {
            break;
        }
        match try_way(way) {
            Ok(()) => return and_failed(Report::ok_with(None, format!("x={word}")), &failed),
            Err(Stop::Next(code)) => {
                last = code;
                failed.push(format!("{word}={code}"));
            }
            Err(Stop::End(report)) => return and_failed(report, &failed),
        }
    }
    and_failed(Report::fail(last), &failed)
}

/// The codes of a removal that another program, a scanner say, holds up for a moment: the file is in use, or the
/// folder is not empty yet because its deleted file is still open somewhere.
#[cfg(any(windows, test))]
pub(crate) const HELD: [u32; 2] = [32, 145];
/// How often such a step is tried in all, and the pause between two tries: about two seconds.
#[cfg(any(windows, test))]
pub(crate) const HELD_TRIES: u32 = 20;
#[cfg(any(windows, test))]
pub(crate) const HELD_PAUSE_MS: u32 = 100;

/// One step of a removal, tried again after `wait` while it fails with one of `HELD` and tries are left. Only the step
/// itself is repeated. `wait` pauses and looks at the folder again, and its failure ends the step.
#[cfg(any(windows, test))]
pub(crate) fn while_held(
    mut step: impl FnMut() -> Result<(), u32>,
    mut wait: impl FnMut() -> Result<(), Stop>,
) -> Result<(), Stop> {
    for _ in 1..HELD_TRIES {
        match step() {
            Err(code) if HELD.contains(&code) => wait()?,
            done => return done.map_err(Stop::Next),
        }
    }
    step().map_err(Stop::Next)
}

/// Whether `rest`, what follows a folder in a path, only leads further down: a backslash before each name, no name
/// empty, `.` or `..`, and no slash or colon in one.
#[cfg(any(windows, test))]
pub(crate) fn leads_down(rest: &[u16]) -> bool {
    let rest = String::from_utf16_lossy(rest);
    let name = |n: &str| !n.is_empty() && n != "." && n != ".." && !n.contains(['/', ':']);
    rest.strip_prefix('\\').is_some_and(|names| names.split('\\').all(name))
}

/// One verb with its checked arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Command {
    Read(Wide),
    List(Wide),
    Write(Wide),
    Mark(Wide),
    Fill { path: Wide, mb: u64, hold: u64 },
    Hardlink { src: Wide, dst: Wide },
    Mkdeep { dir: Wide, levels: u64 },
    Make { path: Wide, kind: Made },
    Loadlib(Wide),
    Ownimage { from: Wide, path: Wide },
    Clear(Wide),
    Wdac(Wide),
    Open(Wide),
    Extend { path: Wide, mb: u64 },
    Allocate { path: Wide, mb: u64 },
    Connect { host: Wide, port: Wide },
    ConnectRetry { host: Wide, port: Wide, seconds: u64 },
    Udp { host: Wide, port: Wide },
    Udpask { host: Wide, port: Wide },
    Listen { port: u16, seconds: u64 },
    Resolve(Wide),
    Dnsq(Wide),
    Rpc(Wide),
    /// The whole command line the child is started with.
    Spawn(Wide),
    Shellexec(ShellTries),
    Com(Broker),
    Openproc(Target),
    Windows,
    Screen,
    Winsta,
    Ownsta,
    Clip,
    Reg { hive: Hive, key: Wide },
    Regwrite { hive: Hive, key: Wide },
    /// The pipe's whole path, `\\.\pipe\NAME` or `\\localhost\pipe\NAME`.
    Pipe(Wide),
    Smbpipe(Wide),
    Pipeserve { path: Wide, seconds: u64, remote: bool },
    Alloc(u64),
    Mapalloc { mb: u64, notouch: bool },
    Meminfo,
    Spin(u64),
    Handles,
    Stdin,
    Token,
    Env(Wide),
    Policies,
}

/// The rights `ownsta` asks for, one at a time: a station's own nine (enumerate desktops, read attributes, the
/// clipboard, make desktops, write attributes, global atoms, exit windows, enumerate, read the screen), then delete,
/// read the access list, change it and change the owner.
#[cfg(any(windows, test))]
pub(crate) const STATION_RIGHTS: [u32; 13] = [
    0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0020, 0x0040, 0x0100, 0x0200, 0x0001_0000, 0x0002_0000, 0x0004_0000,
    0x0008_0000,
];

/// The answer of `ownsta` from its tries (a right and what the call answered): `granted=` the rights held together,
/// `other=` the first error that is not access denied, or 0.
#[cfg(any(windows, test))]
pub(crate) fn own_station(tries: &[(u32, Result<(), u32>)]) -> Report {
    let granted = tries.iter().filter(|(_, r)| r.is_ok()).fold(0, |all, (right, _)| all | right);
    let other = tries.iter().filter_map(|(_, r)| r.err()).find(|e| *e != ACCESS_DENIED).unwrap_or(0);
    Report::ok_with(None, format!("granted=0x{granted:08x} other={other}"))
}

/// The verbs, by the names the line prints.
const VERBS: [&str; 46] = [
    "echo", "read", "list", "write", "mark", "fill", "hardlink", "mkdeep", "make", "loadlib", "ownimage", "clear",
    "wdac", "open", "extend", "allocate", "connect", "udp", "udpask", "listen", "resolve", "dnsq", "rpc", "spawn",
    "shellexec", "com", "openproc", "windows", "screen", "winsta", "ownsta", "clip", "reg", "regwrite", "pipe",
    "smbpipe", "pipeserve", "alloc", "mapalloc", "meminfo", "spin", "handles", "stdin", "token", "env", "policies",
];

/// The probe's whole program: `args` without the program's own name, `out` the standard output, the result the exit
/// code. The line is written with one write, so that a probe ended from outside leaves a whole line or none.
pub(crate) fn main(args: Vec<OsString>, out: &mut dyn Write) -> i32 {
    let known = |v: &OsString| v.to_str().and_then(|v| VERBS.iter().copied().find(|k| *k == v));
    let Some((verb, rest)) = args.split_first().and_then(|(v, rest)| Some((known(v)?, rest))) else {
        let _ = out.write_all(Report::usage().line("?").as_bytes());
        return EXIT_USAGE;
    };
    if verb == "echo" {
        return echo(rest, out);
    }
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match parse(verb, rest) {
        Some(command) => run(command),
        None => Report::usage(),
    }));
    let report = caught.unwrap_or_else(|_| Report::step(0, "panic"));
    let _ = out.write_all(report.line(verb).as_bytes());
    report.exit_code()
}

/// `echo`: each argument on its own line, as UTF-8 (a unit that is not text becomes U+FFFD, as Windows' own
/// conversion makes it), written at once.
fn echo(args: &[OsString], out: &mut dyn Write) -> i32 {
    let mut text = String::new();
    for a in args {
        text.push_str(&a.to_string_lossy());
        text.push('\n');
    }
    if out.write_all(text.as_bytes()).and_then(|()| out.flush()).is_err() {
        // ERROR_WRITE_FAULT, as the trial's said when its standard output failed.
        let report = Report::fail(29);
        let _ = out.write_all(report.line("echo").as_bytes());
        return report.exit_code();
    }
    EXIT_OK
}

#[cfg(windows)]
fn run(command: Command) -> Report {
    crate::win::run(command)
}

#[cfg(not(windows))]
fn run(_command: Command) -> Report {
    Report::step(0, "not_windows")
}

/// An argument as UTF-16 units: on Windows exactly as given, elsewhere through its text.
fn units(arg: &OsStr) -> Wide {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        arg.encode_wide().collect()
    }
    #[cfg(not(windows))]
    {
        arg.to_string_lossy().encode_utf16().collect()
    }
}

/// A decimal number in `lo..=hi`: digits only, at least one (the trial's rule: no sign, no space).
fn number(arg: &OsStr, lo: u64, hi: u64) -> Option<u64> {
    let text = arg.to_str()?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: u64 = text.parse().ok()?;
    (lo..=hi).contains(&v).then_some(v)
}

/// `text` as UTF-16 units.
fn w(text: &str) -> Wide {
    text.encode_utf16().collect()
}

/// The arguments' count checked, and the arguments.
fn exact<const N: usize>(args: &[OsString]) -> Option<&[OsString; N]> {
    args.try_into().ok()
}

fn is(arg: &OsStr, word: &str) -> bool {
    arg.to_str() == Some(word)
}

/// `verb` with its arguments checked as the trial checked them; None for a usage mistake.
pub(crate) fn parse(verb: &str, args: &[OsString]) -> Option<Command> {
    let one = || exact::<1>(args).map(|[a]| units(a));
    let none = |c: Command| exact::<0>(args).map(|_| c);
    let host_port = || {
        let [host, port] = exact::<2>(args)?;
        number(port, 1, 65535)?;
        Some((units(host), units(port)))
    };
    let path_mb = |hi: u64| {
        let [path, mb] = exact::<2>(args)?;
        Some((units(path), number(mb, 1, hi)?))
    };
    // room for a file's name after the path
    let room = |p: Wide| (!p.is_empty() && p.len() + 64 <= PATH_UNITS).then_some(p);
    let key = || {
        let key = one()?;
        let (root, rest) = (key.get(..5)?, key.get(5..)?);
        let hive = if *root == *w(r"HKCU\") {
            Hive::CurrentUser
        } else if *root == *w(r"HKLM\") {
            Hive::LocalMachine
        } else {
            return None;
        };
        Some((hive, rest.to_vec()))
    };
    let command = match verb {
        "read" => Command::Read(one()?),
        "list" => {
            let p = one()?;
            if p.is_empty() || p.len() + 3 > PATH_UNITS {
                return None;
            }
            Command::List(p)
        }
        "write" => Command::Write(room(one()?)?),
        "mark" => Command::Mark(one()?),
        "fill" => match args {
            [path, mb, hold, s] if is(hold, "hold") => {
                Command::Fill { path: units(path), mb: number(mb, 1, 1_048_576)?, hold: number(s, 1, 3600)? }
            }
            [_, _, _, _] => return None,
            _ => {
                let (path, mb) = path_mb(1_048_576)?;
                Command::Fill { path, mb, hold: 0 }
            }
        },
        "hardlink" => {
            let [src, dst] = exact::<2>(args)?;
            Command::Hardlink { src: units(src), dst: units(dst) }
        }
        "mkdeep" => {
            let [dir, levels] = exact::<2>(args)?;
            let (dir, levels) = (units(dir), number(levels, 1, 200)?);
            // The trial's buffer of MAX_PATH * 8 units held the deepest path and its NUL.
            if dir.is_empty() || dir.len() as u64 + 2 * levels + 2 >= 2 * PATH_UNITS as u64 {
                return None;
            }
            Command::Mkdeep { dir, levels }
        }
        "make" => {
            let [path, kind] = exact::<2>(args)?;
            let kind = match kind.to_str() {
                Some("packages") => Made::Packages,
                Some("object") => Made::Object,
                Some("nolist") => Made::NoList,
                Some("deny") => Made::Deny,
                Some("ownerless") => Made::Ownerless,
                _ => return None,
            };
            Command::Make { path: room(units(path))?, kind }
        }
        "loadlib" => Command::Loadlib(one()?),
        "ownimage" => {
            let [from, path] = exact::<2>(args)?;
            Command::Ownimage { from: units(from), path: units(path) }
        }
        "clear" => Command::Clear(room(one()?)?),
        "wdac" => Command::Wdac(one()?),
        "open" => Command::Open(one()?),
        "extend" => {
            let (path, mb) = path_mb(1024)?;
            Command::Extend { path, mb }
        }
        "allocate" => {
            let (path, mb) = path_mb(1024)?;
            Command::Allocate { path, mb }
        }
        "connect" => match args {
            [host, port, seconds] => {
                number(port, 1, 65535)?;
                Command::ConnectRetry { host: units(host), port: units(port), seconds: number(seconds, 1, 3600)? }
            }
            _ => {
                let (host, port) = host_port()?;
                Command::Connect { host, port }
            }
        },
        "udp" => {
            let (host, port) = host_port()?;
            Command::Udp { host, port }
        }
        "udpask" => {
            let (host, port) = host_port()?;
            Command::Udpask { host, port }
        }
        "listen" => {
            let [port, seconds] = exact::<2>(args)?;
            let port = u16::try_from(number(port, 1, 65535)?).ok()?;
            Command::Listen { port, seconds: number(seconds, 0, 86400)? }
        }
        "resolve" => Command::Resolve(one()?),
        "dnsq" => Command::Dnsq(one()?),
        "rpc" => Command::Rpc(one()?),
        "spawn" => Command::Spawn(spawn_line(&one()?)?),
        "shellexec" => Command::Shellexec(shell_tries(one()?)?),
        "com" => {
            let [what] = exact::<1>(args)?;
            match what.to_str() {
                Some("wmi") => Command::Com(Broker::Wmi),
                Some("sched") => Command::Com(Broker::Sched),
                _ => return None,
            }
        }
        "openproc" => {
            let [what] = exact::<1>(args)?;
            if is(what, "parent") {
                Command::Openproc(Target::Parent)
            } else {
                Command::Openproc(Target::Id(u32::try_from(number(what, 0, 0xFFFF_FFFF)?).ok()?))
            }
        }
        "windows" => none(Command::Windows)?,
        "screen" => none(Command::Screen)?,
        "winsta" => none(Command::Winsta)?,
        "ownsta" => none(Command::Ownsta)?,
        "clip" => none(Command::Clip)?,
        "reg" => {
            let (hive, key) = key()?;
            Command::Reg { hive, key }
        }
        "regwrite" => {
            let (hive, key) = key()?;
            Command::Regwrite { hive, key }
        }
        "pipe" => Command::Pipe(pipe_path(r"\\.\pipe\", &one()?)?),
        "smbpipe" => Command::Smbpipe(pipe_path(r"\\localhost\pipe\", &one()?)?),
        "pipeserve" => match args {
            [name, seconds, remote] if is(remote, "remote") => Command::Pipeserve {
                path: pipe_path(r"\\.\pipe\", &units(name))?,
                seconds: number(seconds, 0, 86400)?,
                remote: true,
            },
            [_, _, _] => return None,
            _ => {
                let [name, seconds] = exact::<2>(args)?;
                let seconds = number(seconds, 0, 86400)?;
                Command::Pipeserve { path: pipe_path(r"\\.\pipe\", &units(name))?, seconds, remote: false }
            }
        },
        "alloc" => {
            let [mb] = exact::<1>(args)?;
            Command::Alloc(number(mb, 1, 1_048_576)?)
        }
        "mapalloc" => match args {
            [mb, notouch] if is(notouch, "notouch") => {
                Command::Mapalloc { mb: number(mb, 16, 1_048_576)?, notouch: true }
            }
            [_, _] => return None,
            _ => {
                let [mb] = exact::<1>(args)?;
                Command::Mapalloc { mb: number(mb, 16, 1_048_576)?, notouch: false }
            }
        },
        "meminfo" => none(Command::Meminfo)?,
        "spin" => {
            let [seconds] = exact::<1>(args)?;
            Command::Spin(number(seconds, 0, 86400)?)
        }
        "handles" => none(Command::Handles)?,
        "stdin" => none(Command::Stdin)?,
        "token" => none(Command::Token)?,
        "env" => Command::Env(one()?),
        "policies" => none(Command::Policies)?,
        _ => return None,
    };
    Some(command)
}

/// `\\.\pipe\` or `\\localhost\pipe\` and the name; None for an empty name or a path the trial's buffer of
/// `MAX_PATH * 2` units could not hold.
fn pipe_path(prefix: &str, name: &[u16]) -> Option<Wide> {
    let mut path: Wide = prefix.encode_utf16().collect();
    path.extend_from_slice(name);
    (!name.is_empty() && path.len() < PATH_UNITS / 2).then_some(path)
}

/// The command line `spawn` starts PROGRAM with: the program in double quotes, then ` /c exit` when it is `cmd.exe`
/// (or `cmd`), ` spin 0` when it is the probe itself, else nothing; both arguments make the child exit 0 when it
/// really ran. None when PROGRAM is empty, holds a double quote, or makes a line the trial's buffer could not hold.
pub(crate) fn spawn_line(program: &[u16]) -> Option<Wide> {
    let quote = u16::from(b'"');
    if program.is_empty() || program.contains(&quote) {
        return None;
    }
    let base_at = program.iter().rposition(|&u| u == u16::from(b'\\') || u == u16::from(b'/')).map_or(0, |i| i + 1);
    let base = String::from_utf16_lossy(&program[base_at..]).to_ascii_lowercase();
    let tail = if base == "cmd.exe" || base == "cmd" {
        " /c exit"
    } else if base == PROBE_NAME {
        " spin 0"
    } else {
        ""
    };
    let mut line = vec![quote];
    line.extend_from_slice(program);
    line.push(quote);
    line.extend(tail.encode_utf16());
    (line.len() < PATH_UNITS).then_some(line)
}

/// The two programs `shellexec` asks the shell for, by the file each leaves as its trace and its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShellTries {
    /// The probe itself: PATH, and `mark "PATH"`.
    pub(crate) mark: Wide,
    pub(crate) parameters: Wide,
    /// The system's `cmd.exe`: `PATH.cmd`, and `/c echo MARK cmd>"PATH.cmd"`, which it does without another program.
    pub(crate) cmd_mark: Wide,
    pub(crate) cmd_parameters: Wide,
}

/// The tries for `path`. None for a path that would not reach both programs as it is: empty, ending in a backslash
/// (which would escape the closing quote), with a control character or one that `cmd.exe` reads as its own, or too
/// long, by the measure of `spawn`'s line.
fn shell_tries(path: Wide) -> Option<ShellTries> {
    let its_own = |u: &u16| *u < 0x20 || "%&^\"!|<>".encode_utf16().any(|c| c == *u);
    if path.is_empty() || path.iter().any(its_own) || path.last() == Some(&u16::from(b'\\')) {
        return None;
    }
    let line = |head: &str, path: &[u16]| [&w(head)[..], path, &w("\"")].concat();
    let cmd_mark = [&path[..], &w(".cmd")].concat();
    let (parameters, cmd_parameters) = (line("mark \"", &path), line("/c echo MARK cmd>\"", &cmd_mark));
    (cmd_parameters.len() < PATH_UNITS).then_some(ShellTries { mark: path, parameters, cmd_mark, cmd_parameters })
}

/// The line `mark` writes into its file: the program's own facts, `?` for one that cannot be found.
#[cfg(any(windows, test))]
pub(crate) fn mark_line(appcontainer: Option<bool>, integrity: Option<&str>, job: Option<bool>) -> String {
    let bit = |fact: Option<bool>| match fact {
        Some(true) => "1",
        Some(false) => "0",
        None => "?",
    };
    format!("MARK appcontainer={} integrity={} job={}\n", bit(appcontainer), integrity.unwrap_or("?"), bit(job))
}

/// What `shellexec` found at the marker's path, where nothing was before its call.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Marker {
    /// No file.
    Absent,
    /// A file without a whole line, or one that could not be read: something was made there.
    Unfinished,
    /// The line `mark` writes.
    Said { appcontainer: String, integrity: String, job: String },
    /// A file that holds something else.
    Other,
}

/// Whether what was found at a trace's path (None: no file) holds a whole line, so that another look tells no more.
#[cfg(any(windows, test))]
pub(crate) fn whole(found: Option<&[u8]>) -> bool {
    found.is_some_and(|bytes| bytes.contains(&b'\n'))
}

/// The state of the file `cmd.exe` was asked to write, as `cmd_mark=` prints it: `0` no file, `1` a whole line that
/// starts as it must, `bad` anything else.
#[cfg(any(windows, test))]
pub(crate) fn cmd_trace(found: Option<&[u8]>) -> &'static str {
    match found {
        None => "0",
        Some(bytes) if whole(found) && bytes.starts_with(b"MARK cmd") => "1",
        Some(_) => "bad",
    }
}

#[cfg(any(windows, test))]
impl Marker {
    /// The marker by what was found at its path (None: no file).
    pub(crate) fn of(found: Option<&[u8]>) -> Marker {
        found.map_or(Marker::Absent, Marker::read)
    }

    /// The marker in a file that holds `bytes`.
    fn read(bytes: &[u8]) -> Marker {
        if !whole(Some(bytes)) {
            return Marker::Unfinished;
        }
        Marker::said(bytes).unwrap_or(Marker::Other)
    }

    /// Exactly the line of `mark_line`: nothing else can put a word into the answer's line.
    fn said(bytes: &[u8]) -> Option<Marker> {
        let line = std::str::from_utf8(bytes).ok()?.strip_suffix('\n')?;
        let (appcontainer, rest) = line.strip_prefix("MARK appcontainer=")?.split_once(" integrity=")?;
        let (integrity, job) = rest.split_once(" job=")?;
        let bit = |v: &str| matches!(v, "0" | "1" | "?");
        let word = integrity == "?" || (!integrity.is_empty() && integrity.bytes().all(|b| b.is_ascii_lowercase()));
        (bit(appcontainer) && bit(job) && word).then(|| Marker::Said {
            appcontainer: appcontainer.to_string(),
            integrity: integrity.to_string(),
            job: job.to_string(),
        })
    }

    /// The marker's fields in `shellexec`'s line. A file without a whole line is `bad`, not `0`: only a program that
    /// started can have made it.
    fn fields(&self) -> String {
        match self {
            Marker::Absent => "mark=0".into(),
            Marker::Unfinished | Marker::Other => "mark=bad".into(),
            Marker::Said { appcontainer, integrity, job } => {
                format!("mark=1 m_appcontainer={appcontainer} m_integrity={integrity} m_job={job}")
            }
        }
    }
}

/// How `shellexec`'s first call, for the system's `cmd.exe`, went.
#[cfg(any(windows, test))]
pub(crate) struct FirstCall {
    /// A yes, or the call's error code.
    pub(crate) said: Result<(), u32>,
    /// A process handle came back, whatever the call said.
    pub(crate) handle: bool,
    /// `cmd_trace`'s word.
    pub(crate) trace: &'static str,
}

/// What `shellexec` adds to its answer once the calls were made: the marker's fields, the `hInstApp` of the call for
/// the probe itself, the first call, and the last call's answer (`ghost`: `ok` for a yes, else its error code; `?`
/// when it could not be made).
#[cfg(any(windows, test))]
pub(crate) fn shell_fields(marker: &Marker, inst: usize, first: &FirstCall, ghost: &str) -> String {
    let cmd = first.said.map_or_else(|e| e.to_string(), |()| "ok".into());
    let (handle, trace) = (u8::from(first.handle), first.trace);
    format!("{} inst={inst} cmd={cmd} cmd_handle={handle} cmd_mark={trace} ghost={ghost}", marker.fields())
}

/// The same fields when the shell was never called.
#[cfg(any(windows, test))]
pub(crate) const SHELL_UNTRIED: &str = "mark=- inst=- cmd=- cmd_handle=- cmd_mark=- ghost=-";

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(args: &[&str]) -> (i32, String) {
        let mut out = Vec::new();
        let rc = main(args.iter().map(OsString::from).collect(), &mut out);
        (rc, String::from_utf8(out).unwrap())
    }

    fn parsed(args: &[&str]) -> Option<Command> {
        let rest: Vec<OsString> = args[1..].iter().map(OsString::from).collect();
        parse(args[0], &rest)
    }

    #[test]
    fn the_line_has_the_trials_form() {
        assert_eq!(Report::ok(None).line("read"), "PROBE read ok 0\n");
        assert_eq!(Report::ok(Some(3)).line("list"), "PROBE list ok 0 n=3\n");
        assert_eq!(Report::ok_with(Some(2), "got=1".into()).line("clip"), "PROBE clip ok 0 n=2 got=1\n");
        assert_eq!(Report::ok_with(None, "a=1 b=2".into()).line("token"), "PROBE token ok 0 a=1 b=2\n");
        assert_eq!(Report::fail(5).line("read"), "PROBE read refused 5\n");
        assert_eq!(Report::fail(2).line("read"), "PROBE read error 2\n");
        assert_eq!(Report::fail(10013).line("read"), "PROBE read error 10013\n");
        assert_eq!(Report::fail_n(112, 7).line("fill"), "PROBE fill error 112 n=7\n");
        assert_eq!(Report::fail_n(5, 0).line("alloc"), "PROBE alloc refused 5 n=0\n");
        assert_eq!(Report::fail_with(5, "q=open".into()).line("token"), "PROBE token refused 5 q=open\n");
        assert_eq!(Report::socket_fail(10013).line("connect"), "PROBE connect refused 10013\n");
        assert_eq!(Report::socket_fail(5).line("connect"), "PROBE connect refused 5\n");
        assert_eq!(Report::socket_fail(10060).line("connect"), "PROBE connect error 10060\n");
        assert_eq!(Report::refused(CHILD_BLOCKED).line("spawn"), "PROBE spawn refused 367\n");
        assert_eq!(Report::error_only(5).line("hardlink"), "PROBE hardlink error 5\n");
        assert_eq!(Report::step(5, "delete").line("write"), "PROBE write error 5 q=delete\n");
        assert_eq!(Report::com(0x8007_0005, "create").line("com"), "PROBE com error 0x80070005 q=create\n");
        assert_eq!(Report::com(1, "init").line("com"), "PROBE com error 0x00000001 q=init\n");
        assert_eq!(Report::usage().line("?"), "PROBE ? usage 0\n");
    }

    #[test]
    fn the_shellexec_line_ends_with_the_marker_the_instance_the_first_call_the_ghost_and_the_com_entry() {
        let end = |r: Report, m: &Marker, first: FirstCall, ghost: &str| {
            r.and(&shell_fields(m, 42, &first, ghost)).and("init=0x80070005").line("shellexec")
        };
        let first = |said, handle, trace| FirstCall { said, handle, trace };
        let said = Marker::read(b"MARK appcontainer=0 integrity=medium job=1\n");
        assert_eq!(
            end(Report::ok(Some(0)), &said, first(Ok(()), true, "1"), "2"),
            "PROBE shellexec ok 0 n=0 mark=1 m_appcontainer=0 m_integrity=medium m_job=1 inst=42 cmd=ok \
             cmd_handle=1 cmd_mark=1 ghost=2 init=0x80070005\n"
        );
        assert_eq!(
            end(Report::ok_with(None, "started=1 q=handle".into()), &Marker::Absent, first(Ok(()), false, "0"), "ok"),
            "PROBE shellexec ok 0 started=1 q=handle mark=0 inst=42 cmd=ok cmd_handle=0 cmd_mark=0 ghost=ok \
             init=0x80070005\n"
        );
        assert_eq!(
            end(Report::refused(5).and("started=1"), &Marker::Absent, first(Err(5), true, "bad"), "5"),
            "PROBE shellexec refused 5 started=1 mark=0 inst=42 cmd=5 cmd_handle=1 cmd_mark=bad ghost=5 \
             init=0x80070005\n"
        );
        assert_eq!(
            Report::step(5, "stale").and(SHELL_UNTRIED).and("init=0x00000000").line("shellexec"),
            "PROBE shellexec error 5 q=stale mark=- inst=- cmd=- cmd_handle=- cmd_mark=- ghost=- init=0x00000000\n"
        );
    }

    #[test]
    fn what_is_at_a_traces_path_is_read_as_a_whole_line_or_not() {
        assert_eq!((Marker::of(None), cmd_trace(None)), (Marker::Absent, "0"));
        assert_eq!(Marker::of(Some(b"")), Marker::Unfinished);
        assert!(!whole(None) && !whole(Some(b"")) && !whole(Some(b"MARK cmd")) && whole(Some(b"MARK cmd\r\n")));
        for (bytes, want) in [
            (&b"MARK cmd\r\n"[..], "1"),
            (b"MARK cmd\n", "1"),
            (b"", "bad"),
            (b"MARK cmd", "bad"),
            (b"\r\n", "bad"),
            (b"xMARK cmd\r\n", "bad"),
            (b"MARK appcontainer=0 integrity=low job=0\n", "bad"),
        ] {
            assert_eq!(cmd_trace(Some(bytes)), want, "{bytes:?}");
        }
    }

    #[test]
    fn a_marker_is_one_whole_line_with_its_three_facts() {
        assert_eq!(mark_line(Some(true), Some("low"), Some(true)), "MARK appcontainer=1 integrity=low job=1\n");
        assert_eq!(mark_line(Some(false), Some("high"), Some(false)), "MARK appcontainer=0 integrity=high job=0\n");
        assert_eq!(mark_line(None, None, None), "MARK appcontainer=? integrity=? job=?\n");
        for line in [mark_line(Some(true), Some("low"), Some(false)), mark_line(None, None, None)] {
            assert!(matches!(Marker::read(line.as_bytes()), Marker::Said { .. }), "{line}");
        }
        // the file is there, its line is not whole yet
        for part in ["", "MARK", "MARK appcontainer=1 integrity=low job=1"] {
            let m = Marker::read(part.as_bytes());
            assert_eq!((&m, m.fields().as_str()), (&Marker::Unfinished, "mark=bad"), "{part:?}");
        }
        for other in [
            "\n",
            "x\n",
            "MARK appcontainer=2 integrity=low job=1\n",
            "MARK appcontainer=1 integrity= job=1\n",
            "MARK appcontainer=1 integrity=a=b job=1\n",
            "MARK appcontainer=1 integrity=LOW job=1\n",
            "MARK appcontainer=1 integrity=low job=x\n",
            "MARK appcontainer=1 integrity=low\n",
            "MARK appcontainer=1 integrity=low job=1 more=1\n",
            "MARK appcontainer=1 integrity=low job=1\r\n",
            "MARK appcontainer=1 integrity=low job=1\n\n",
        ] {
            let m = Marker::read(other.as_bytes());
            assert_eq!((&m, m.fields().as_str()), (&Marker::Other, "mark=bad"), "{other:?}");
        }
        assert_eq!(Marker::read(b"\xff\xfe\n"), Marker::Other);
        assert_eq!(Marker::Absent.fields(), "mark=0");
    }

    #[test]
    fn mark_and_shellexec_take_the_markers_path() {
        assert_eq!(parsed(&["mark", r"d\m"]), Some(Command::Mark(w(r"d\m"))));
        let tries = ShellTries {
            mark: w(r"d e\m.mark"),
            parameters: w("mark \"d e\\m.mark\""),
            cmd_mark: w(r"d e\m.mark.cmd"),
            cmd_parameters: w("/c echo MARK cmd>\"d e\\m.mark.cmd\""),
        };
        assert_eq!(parsed(&["shellexec", r"d e\m.mark"]), Some(Command::Shellexec(tries)));
        // empty, ending in a backslash, or with a character the system's command program reads as its own
        for bad in ["", r"d\", "a\"b", "a%b", "a&b", "a^b", "a!b", "a|b", "a<b", "a>b", "a\nb"] {
            assert_eq!(probe(&["shellexec", bad]), (2, "PROBE shellexec usage 0\n".into()), "{bad:?}");
        }
        assert!(parsed(&["shellexec", &"a".repeat(1016)]).is_some());
        assert_eq!(parsed(&["shellexec", &"a".repeat(1017)]), None);
    }

    #[test]
    fn each_made_list_names_the_user_and_the_container_a_denial_first() {
        use Entry::{Allowed, AllowedObject, Denied};
        use Who::{Container, OwnerRights, RestrictedPackages, User};
        let all = ALL_RIGHTS;
        let (user, container) = ((Allowed, User, all), (Allowed, Container, all));
        let unlisted = (Denied, User, LIST_RIGHT);
        let restricted = (Allowed, RestrictedPackages, READ_RIGHTS);
        assert_eq!(Made::Packages.list(), Some(&[user, container, restricted][..]));
        assert_eq!(Made::Object.list(), Some(&[user, (AllowedObject, Container, all)][..]));
        assert_eq!(Made::NoList.list(), None);
        assert_eq!(Made::Deny.list(), Some(&[unlisted, user, container][..]));
        let (owner, adds) = ((Allowed, OwnerRights, READ_RIGHTS), (Allowed, User, ADD_RIGHTS));
        assert_eq!(Made::Ownerless.list(), Some(&[unlisted, owner, adds, container][..]));
        assert_eq!(OWN_LIST, [user, container]);
        // the rights the user keeps there: no right to list, to delete, or to change the list or the owner
        assert_eq!((ADD_RIGHTS | READ_RIGHTS) & !LIST_RIGHT & 0x000D_0001, 0);
        let folders = [Made::Packages, Made::Object, Made::NoList, Made::Deny, Made::Ownerless].map(Made::folder);
        assert_eq!(folders, [false, false, false, true, true]);
    }

    #[test]
    fn clear_tries_its_ways_in_turn_and_the_raised_one_only_when_raised() {
        let run = |raised: bool, worked: Option<Way>| {
            let mut tried = Vec::new();
            let report = cleared(raised, |way| {
                tried.push(way);
                if Some(way) == worked { Ok(()) } else { Err(Stop::Next(tried.len() as u32 + 4)) }
            });
            (report.line("clear"), tried)
        };
        let all = [Way::Plain, Way::List, Way::Named, Way::Raised];
        // each way that failed before is named with its code
        let answers = ["x=plain", "x=list plain=5", "x=named plain=5 list=6", "x=raised plain=5 list=6 named=7"];
        for (i, fields) in answers.into_iter().enumerate() {
            assert_eq!(run(true, Some(all[i])), (format!("PROBE clear ok 0 {fields}\n"), all[..=i].to_vec()));
        }
        // none worked: the last code, and without raised rights the last way was not tried
        let three = "PROBE clear error 7 plain=5 list=6 named=7\n";
        assert_eq!(run(true, None), ("PROBE clear error 8 plain=5 list=6 named=7 raised=8\n".into(), all.to_vec()));
        assert_eq!(run(false, None), (three.into(), all[..3].to_vec()));
        assert_eq!(run(false, Some(Way::Raised)), (three.into(), all[..3].to_vec()));
        let refused = cleared(false, |_| Err(Stop::Next(5)));
        assert_eq!(refused.line("clear"), "PROBE clear refused 5 plain=5 list=5 named=5\n");
        // a path that is not the folder's ends it at once
        let mut n = 0;
        let ended = cleared(true, |_| {
            n += 1;
            Err(Stop::End(Report::step(161, "outside")))
        });
        assert_eq!((ended.line("clear").as_str(), n), ("PROBE clear error 161 q=outside\n", 1));
        // so does a folder that turns out to hold more, and the way that failed before it is not lost
        let ended = cleared(true, |way| match way {
            Way::Plain => Err(Stop::Next(5)),
            _ => Err(Stop::End(Report::step(145, "other"))),
        });
        assert_eq!(ended.line("clear"), "PROBE clear error 145 q=other plain=5\n");
    }

    #[test]
    fn a_held_step_of_a_removal_is_tried_again_for_a_short_time_and_no_other() {
        // the answers of the step in turn, the last one again and again; the result, the tries and the waits
        let run = |answers: &[Result<(), u32>]| {
            let (mut tries, mut waits) = (0, 0);
            let step = || {
                tries += 1;
                answers[(tries - 1).min(answers.len() - 1)]
            };
            let wait = || {
                waits += 1;
                Ok(())
            };
            (while_held(step, wait), tries, waits)
        };
        assert_eq!(run(&[Ok(())]), (Ok(()), 1, 0));
        assert_eq!(run(&[Err(32), Err(145), Ok(())]), (Ok(()), 3, 2));
        assert_eq!(run(&[Err(32), Err(5)]), (Err(Stop::Next(5)), 2, 1));
        for code in [2, 5, 1300] {
            assert_eq!(run(&[Err(code)]), (Err(Stop::Next(code)), 1, 0), "{code}");
        }
        let (tries, waits) = (HELD_TRIES as usize, HELD_TRIES as usize - 1);
        for code in [32, 145] {
            assert_eq!(run(&[Err(code)]), (Err(Stop::Next(code)), tries, waits), "{code}");
        }
        // about two seconds for a step: two steps in each of four ways stay far below the step's own limit
        let longest = 8 * (HELD_TRIES - 1) * HELD_PAUSE_MS;
        assert!((1000..=2000).contains(&((HELD_TRIES - 1) * HELD_PAUSE_MS)) && longest < 30_000, "{longest}");
        // the look at the folder after a wait can end it
        let mut tries = 0;
        let step = || {
            tries += 1;
            Err(32)
        };
        let ended = while_held(step, || Err(Stop::End(Report::step(161, "link"))));
        assert_eq!((ended, tries), (Err(Stop::End(Report::step(161, "link"))), 1));
    }

    #[test]
    fn a_path_below_a_folder_only_leads_down() {
        for good in [r"\a", r"\run\r\s43\own", r"\a b\c.d"] {
            assert!(leads_down(&w(good)), "{good}");
        }
        for bad in ["", "x", r"\", r"\a\", r"\\a", r"\a\\b", r"\.", r"\..", r"\a\..\b", r"\a\.\b", r"\a/b", r"\a:b"] {
            assert!(!leads_down(&w(bad)), "{bad}");
        }
    }

    #[test]
    fn the_ownsta_line_gives_the_mask_and_the_first_other_error() {
        let line = |tries: &[(u32, Result<(), u32>)]| own_station(tries).line("ownsta");
        assert_eq!(line(&[]), "PROBE ownsta ok 0 granted=0x00000000 other=0\n");
        let tries = [(0x0001, Ok(())), (0x0002, Ok(())), (0x0004, Err(5)), (0x0002_0000, Ok(()))];
        assert_eq!(line(&tries), "PROBE ownsta ok 0 granted=0x00020003 other=0\n");
        let tries = [(0x0001, Err(6)), (0x0002, Err(5)), (0x0008_0000, Ok(())), (0x0004, Err(87))];
        assert_eq!(line(&tries), "PROBE ownsta ok 0 granted=0x00080000 other=6\n");
        // the thirteen rights are single ones, each asked once
        assert_eq!(STATION_RIGHTS.len(), 13);
        assert!(STATION_RIGHTS.iter().all(|r| r.count_ones() == 1));
        assert_eq!(STATION_RIGHTS.iter().fold(0, |all, r| all | r), 0x000F_037F);
    }

    #[test]
    fn each_status_has_its_exit_code() {
        assert_eq!(Report::ok(None).exit_code(), 0);
        assert_eq!(Report::usage().exit_code(), 2);
        assert_eq!(Report::fail(5).exit_code(), 3);
        assert_eq!(Report::refused(367).exit_code(), 3);
        assert_eq!(Report::fail(2).exit_code(), 4);
        assert_eq!(Report::step(5, "x").exit_code(), 4);
        assert_eq!(Report::com(5, "x").exit_code(), 4);
    }

    #[test]
    fn no_verb_or_an_unknown_one_is_a_usage_mistake_without_a_name() {
        assert_eq!(probe(&[]), (2, "PROBE ? usage 0\n".into()));
        assert_eq!(probe(&["nothing"]), (2, "PROBE ? usage 0\n".into()));
        assert_eq!(probe(&["READ", "x"]), (2, "PROBE ? usage 0\n".into()));
        assert_eq!(probe(&[""]), (2, "PROBE ? usage 0\n".into()));
    }

    #[test]
    fn a_wrong_count_of_arguments_is_a_usage_mistake_of_the_verb() {
        let cases: &[&[&str]] = &[
            &["read"],
            &["read", "a", "b"],
            &["list"],
            &["write"],
            &["mark"],
            &["mark", "a", "b"],
            &["fill", "a"],
            &["fill", "a", "1", "hold"],
            &["fill", "a", "1", "keep", "1"],
            &["hardlink", "a"],
            &["mkdeep", "a"],
            &["make"],
            &["make", "a"],
            &["make", "a", "deny", "b"],
            &["loadlib"],
            &["ownimage"],
            &["ownimage", "a"],
            &["ownimage", "a", "b", "c"],
            &["clear"],
            &["clear", "a", "b"],
            &["wdac"],
            &["open"],
            &["extend", "a"],
            &["allocate", "a"],
            &["connect", "h"],
            &["connect", "h", "1", "1", "1"],
            &["udp", "h"],
            &["udpask", "h"],
            &["listen", "1"],
            &["resolve"],
            &["dnsq"],
            &["rpc"],
            &["spawn"],
            &["shellexec"],
            &["shellexec", "a", "b"],
            &["com"],
            &["openproc"],
            &["windows", "x"],
            &["screen", "x"],
            &["winsta", "x"],
            &["ownsta", "x"],
            &["clip", "x"],
            &["reg"],
            &["regwrite"],
            &["pipe"],
            &["smbpipe"],
            &["pipeserve", "p"],
            &["pipeserve", "p", "1", "local"],
            &["alloc"],
            &["mapalloc"],
            &["mapalloc", "16", "touch"],
            &["meminfo", "x"],
            &["spin"],
            &["handles", "x"],
            &["stdin", "x"],
            &["token", "x"],
            &["env"],
            &["policies", "x"],
        ];
        for args in cases {
            assert_eq!(probe(args), (2, format!("PROBE {} usage 0\n", args[0])), "{args:?}");
        }
    }

    #[test]
    fn numbers_are_digits_only_and_in_the_trials_ranges() {
        for bad in ["0", "201", "", "+5", " 5", "5 ", "-1", "5x", "99999999999999999999999"] {
            assert_eq!(parsed(&["mkdeep", "d", bad]), None, "{bad:?}");
        }
        assert_eq!(parsed(&["mkdeep", "d", "200"]), Some(Command::Mkdeep { dir: w("d"), levels: 200 }));
        assert_eq!(parsed(&["mkdeep", "d", "007"]), Some(Command::Mkdeep { dir: w("d"), levels: 7 }));
        assert_eq!(parsed(&["spin", "0"]), Some(Command::Spin(0)));
        assert_eq!(parsed(&["spin", "86400"]), Some(Command::Spin(86400)));
        assert_eq!(parsed(&["spin", "86401"]), None);
        assert_eq!(parsed(&["alloc", "0"]), None);
        assert_eq!(parsed(&["alloc", "1048576"]), Some(Command::Alloc(1_048_576)));
        assert_eq!(parsed(&["alloc", "1048577"]), None);
        assert_eq!(parsed(&["mapalloc", "15"]), None);
        assert_eq!(parsed(&["mapalloc", "16"]), Some(Command::Mapalloc { mb: 16, notouch: false }));
        assert_eq!(parsed(&["mapalloc", "2048", "notouch"]), Some(Command::Mapalloc { mb: 2048, notouch: true }));
        assert_eq!(parsed(&["extend", "p", "1025"]), None);
        assert_eq!(parsed(&["extend", "p", "1024"]), Some(Command::Extend { path: w("p"), mb: 1024 }));
        assert_eq!(parsed(&["allocate", "p", "1"]), Some(Command::Allocate { path: w("p"), mb: 1 }));
        assert_eq!(parsed(&["fill", "p", "300"]), Some(Command::Fill { path: w("p"), mb: 300, hold: 0 }));
        let held = Command::Fill { path: w("p"), mb: 300, hold: 20 };
        assert_eq!(parsed(&["fill", "p", "300", "hold", "20"]), Some(held));
        assert_eq!(parsed(&["fill", "p", "300", "hold", "0"]), None);
        assert_eq!(parsed(&["fill", "p", "300", "hold", "3601"]), None);
        assert_eq!(parsed(&["listen", "47801", "30"]), Some(Command::Listen { port: 47801, seconds: 30 }));
        assert_eq!(parsed(&["listen", "0", "30"]), None);
        assert_eq!(parsed(&["listen", "65536", "30"]), None);
        assert_eq!(parsed(&["listen", "1", "0"]), Some(Command::Listen { port: 1, seconds: 0 }));
        assert_eq!(parsed(&["listen", "1", "86401"]), None);
        assert_eq!(parsed(&["pipeserve", "p", "86401"]), None);
    }

    #[test]
    fn connect_has_two_forms_and_keeps_the_port_as_written() {
        assert_eq!(
            parsed(&["connect", "127.0.0.1", "047801"]),
            Some(Command::Connect { host: w("127.0.0.1"), port: w("047801") })
        );
        assert_eq!(
            parsed(&["connect", "127.0.0.1", "47805", "40"]),
            Some(Command::ConnectRetry { host: w("127.0.0.1"), port: w("47805"), seconds: 40 })
        );
        assert_eq!(parsed(&["connect", "h", "0"]), None);
        assert_eq!(parsed(&["connect", "h", "65536"]), None);
        assert_eq!(parsed(&["connect", "h", "1", "0"]), None);
        assert_eq!(parsed(&["connect", "h", "1", "3601"]), None);
        assert_eq!(parsed(&["udp", "h", "53"]), Some(Command::Udp { host: w("h"), port: w("53") }));
        assert_eq!(parsed(&["udpask", "h", "53"]), Some(Command::Udpask { host: w("h"), port: w("53") }));
        assert_eq!(parsed(&["udpask", "h", "x"]), None);
    }

    #[test]
    fn the_words_among_the_arguments_are_exact() {
        assert_eq!(parsed(&["com", "wmi"]), Some(Command::Com(Broker::Wmi)));
        assert_eq!(parsed(&["com", "sched"]), Some(Command::Com(Broker::Sched)));
        assert_eq!(parsed(&["com", "WMI"]), None);
        assert_eq!(parsed(&["openproc", "parent"]), Some(Command::Openproc(Target::Parent)));
        assert_eq!(parsed(&["openproc", "0"]), Some(Command::Openproc(Target::Id(0))));
        assert_eq!(parsed(&["openproc", "4294967295"]), Some(Command::Openproc(Target::Id(u32::MAX))));
        assert_eq!(parsed(&["openproc", "4294967296"]), None);
        assert_eq!(parsed(&["openproc", "Parent"]), None);
        assert_eq!(parsed(&["mapalloc", "16", "NOTOUCH"]), None);
        assert_eq!(parsed(&["pipeserve", "p", "12", "Remote"]), None);
        for kind in ["", "Deny", "DENY", "owner", "none", "list", "deny "] {
            assert_eq!(probe(&["make", "p", kind]), (2, "PROBE make usage 0\n".into()), "{kind:?}");
        }
    }

    #[test]
    fn make_ownimage_and_clear_take_their_paths() {
        for (word, kind) in [
            ("packages", Made::Packages),
            ("object", Made::Object),
            ("nolist", Made::NoList),
            ("deny", Made::Deny),
            ("ownerless", Made::Ownerless),
        ] {
            assert_eq!(parsed(&["make", r"d e\f", word]), Some(Command::Make { path: w(r"d e\f"), kind }), "{word}");
        }
        assert_eq!(parsed(&["ownimage", "a", r"d\b"]), Some(Command::Ownimage { from: w("a"), path: w(r"d\b") }));
        assert_eq!(parsed(&["clear", r"d\own"]), Some(Command::Clear(w(r"d\own"))));
    }

    #[test]
    fn a_registry_key_starts_with_one_of_two_roots_written_exactly() {
        assert_eq!(
            parsed(&["reg", r"HKCU\Software\X"]),
            Some(Command::Reg { hive: Hive::CurrentUser, key: w(r"Software\X") })
        );
        assert_eq!(
            parsed(&["regwrite", r"HKLM\SOFTWARE"]),
            Some(Command::Regwrite { hive: Hive::LocalMachine, key: w("SOFTWARE") })
        );
        assert_eq!(parsed(&["reg", r"HKCU\"]), Some(Command::Reg { hive: Hive::CurrentUser, key: w("") }));
        for bad in [r"hkcu\Software", "HKCU", r"HKEY_CURRENT_USER\Software", r"HKCR\x", r"HKCU/Software"] {
            assert_eq!(parsed(&["reg", bad]), None, "{bad}");
            assert_eq!(parsed(&["regwrite", bad]), None, "{bad}");
        }
    }

    #[test]
    fn a_pipe_is_named_by_its_whole_path() {
        assert_eq!(parsed(&["pipe", "p-1"]), Some(Command::Pipe(w(r"\\.\pipe\p-1"))));
        assert_eq!(parsed(&["smbpipe", "p-3"]), Some(Command::Smbpipe(w(r"\\localhost\pipe\p-3"))));
        assert_eq!(
            parsed(&["pipeserve", "p-3", "12", "remote"]),
            Some(Command::Pipeserve { path: w(r"\\.\pipe\p-3"), seconds: 12, remote: true })
        );
        assert_eq!(
            parsed(&["pipeserve", "p-1", "12"]),
            Some(Command::Pipeserve { path: w(r"\\.\pipe\p-1"), seconds: 12, remote: false })
        );
        assert_eq!(parsed(&["pipe", ""]), None);
        assert_eq!(parsed(&["pipeserve", "", "1"]), None);
        assert_eq!(parsed(&["pipe", &"p".repeat(511)]), None);
        assert!(parsed(&["pipe", &"p".repeat(510)]).is_some());
    }

    #[test]
    fn spawn_gives_cmd_and_the_probe_their_arguments() {
        let line = |p: &str| spawn_line(&w(p)).map(|l| String::from_utf16(&l).unwrap());
        assert_eq!(line(r"\x\cmd.exe").as_deref(), Some(r#""\x\cmd.exe" /c exit"#));
        assert_eq!(line("CMD").as_deref(), Some(r#""CMD" /c exit"#));
        assert_eq!(line(r"d/Cmd.Exe").as_deref(), Some(r#""d/Cmd.Exe" /c exit"#));
        assert_eq!(line(r"p\lazymkv-menu-probe.exe").as_deref(), Some(r#""p\lazymkv-menu-probe.exe" spin 0"#));
        assert_eq!(line(r"p\LAZYMKV-MENU-PROBE.EXE").as_deref(), Some(r#""p\LAZYMKV-MENU-PROBE.EXE" spin 0"#));
        assert_eq!(line(r"p\probe.exe").as_deref(), Some(r#""p\probe.exe""#));
        assert_eq!(line(r"p\cmd.exe.bak").as_deref(), Some(r#""p\cmd.exe.bak""#));
        assert_eq!(line(""), None);
        assert_eq!(line(r#"a"b"#), None);
        assert_eq!(probe(&["spawn", r#"a"b"#]), (2, "PROBE spawn usage 0\n".into()));
    }

    #[test]
    fn paths_too_long_for_the_trials_buffers_are_usage_mistakes() {
        assert!(parsed(&["list", &"a".repeat(1037)]).is_some());
        assert_eq!(parsed(&["list", &"a".repeat(1038)]), None);
        assert_eq!(parsed(&["list", ""]), None);
        assert!(parsed(&["write", &"a".repeat(976)]).is_some());
        assert_eq!(parsed(&["write", &"a".repeat(977)]), None);
        assert_eq!(parsed(&["write", ""]), None);
        for (verb, kind) in [("make", Some("deny")), ("clear", None)] {
            let line = |path: &str| parsed(&[verb, path].into_iter().chain(kind).collect::<Vec<_>>());
            assert!(line(&"a".repeat(976)).is_some(), "{verb}");
            assert_eq!(line(&"a".repeat(977)), None, "{verb}");
            assert_eq!(line(""), None, "{verb}");
        }
        assert!(parsed(&["mkdeep", &"a".repeat(1677), "200"]).is_some());
        assert_eq!(parsed(&["mkdeep", &"a".repeat(1678), "200"]), None);
        assert_eq!(parsed(&["mkdeep", "", "1"]), None);
    }

    #[test]
    fn the_verbs_without_arguments_parse() {
        for (verb, command) in [
            ("windows", Command::Windows),
            ("screen", Command::Screen),
            ("winsta", Command::Winsta),
            ("ownsta", Command::Ownsta),
            ("clip", Command::Clip),
            ("meminfo", Command::Meminfo),
            ("handles", Command::Handles),
            ("stdin", Command::Stdin),
            ("token", Command::Token),
            ("policies", Command::Policies),
        ] {
            assert_eq!(parsed(&[verb]), Some(command), "{verb}");
        }
        assert_eq!(parsed(&["env", "TEMP"]), Some(Command::Env(w("TEMP"))));
        assert_eq!(parsed(&["read", "a b"]), Some(Command::Read(w("a b"))));
        assert_eq!(parsed(&["hardlink", "a", "b"]), Some(Command::Hardlink { src: w("a"), dst: w("b") }));
        assert_eq!(parsed(&["rpc", "epmapper"]), Some(Command::Rpc(w("epmapper"))));
    }

    #[test]
    fn every_verb_but_echo_is_known_by_its_name() {
        assert_eq!(VERBS.len(), 46);
        for verb in VERBS.iter().filter(|v| **v != "echo") {
            // No verb takes five arguments, so this runs nothing.
            assert_eq!(probe(&[verb, "x", "x", "x", "x", "x"]), (2, format!("PROBE {verb} usage 0\n")), "{verb}");
        }
    }

    #[test]
    fn echo_prints_its_arguments_one_a_line_and_no_probe_line() {
        assert_eq!(probe(&["echo", "a b", "c\"d", "e\\", ""]), (0, "a b\nc\"d\ne\\\n\n".into()));
        assert_eq!(probe(&["echo"]), (0, String::new()));
        assert_eq!(probe(&["echo", "é"]), (0, "é\n".into()));
    }

    #[test]
    fn echo_says_when_its_output_fails() {
        struct Shut;
        impl Write for Shut {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("shut"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        assert_eq!(main(vec!["echo".into(), "a".into()], &mut Shut), EXIT_ERROR);
    }

    #[cfg(not(windows))]
    #[test]
    fn elsewhere_every_verb_but_echo_says_not_windows() {
        assert_eq!(probe(&["read", "x"]), (4, "PROBE read error 0 q=not_windows\n".into()));
        assert_eq!(probe(&["policies"]), (4, "PROBE policies error 0 q=not_windows\n".into()));
        assert_eq!(probe(&["com", "wmi"]), (4, "PROBE com error 0 q=not_windows\n".into()));
        assert_eq!(probe(&["com", "x"]), (2, "PROBE com usage 0\n".into()));
    }
}
