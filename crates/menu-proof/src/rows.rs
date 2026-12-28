//! The containment table's rows, as data. A row is the trial's (`build_rows` of its containment table, with its
//! `setup` row first), renamed and moved to this layout where the plan says so, or one of the 13 rows the plan adds,
//! or `winsta.own_rights`, what the contained program may do with the window station it is on, or `lock.user_busy`,
//! one user's second launch from another work folder, or `broker.shell_late`, the last, which looks once more for what
//! `broker.shell` may have started, or one of seven about files and folders whose access list the contained program
//! chooses itself: what it leaves open to a later launch (`leave.packages`, `leave.object`, `leave.nolist`), an image
//! it may run (`load.own_image`), and folders that the launcher should not be able to walk after the run
//! (`own.deny_folder`, `own.ownerless_folder`, and `own.folders_after`, a launch once both are gone).
//!
//! No row holds a real path, name or address: every one is written with placeholders that the conductor fills in
//! only when it builds a command (`@work@`, `@programs@`, `@java_home@`, `@test_builds@`, `@launcher@`, the
//! environment's `@user_profile@`, `@local_app_data@`, `@user_temp@`, `@system@`, `@system_drive@`, `@system_unc@`,
//! `@program_files@`, `@program_data@`, the values file's `@engine_dir@`, `@makemkv_dir@`, `@outside_host@`,
//! `@outside_port@`, `@machine_name@`, and the four worked out before the first row: `@work_parent@`,
//! `@work_second@`, `@commit_floor@` and `@short_name@`). A row that names a key with no value is SKIP, decided before
//! any of it runs.
//!
//! The work folder's layout (made by the conductor): `disc\a` (`a.txt`), `disc\b` (`b.txt`), `disc\j` (a junction to
//! `disc\a`), `disc\sp ace` (`sp.txt`), `run\a\s1` (`rel.txt`), `run\a\s0` (`x.txt`), `run\b\s1` (`x.txt`),
//! `run\a\longfoldername1`, `run\p`, `run\r\s01` to `run\r\s44`, and the file `kept.txt`.
//! The second work folder, beside it, holds `disc\a` (`a.txt`) and `run\s1` for `lock.user_busy`.

/// Where a placeholder starts and ends.
pub const MARK: char = '@';

pub const WORK: &str = "@work@";
pub const PROGRAMS: &str = "@programs@";
pub const LAUNCHER: &str = "@launcher@";
pub const PROBE: &str = r"@programs@\lazymkv-menu-probe.exe";
pub const DISC_A: &str = r"@work@\disc\a";
pub const DISC_B: &str = r"@work@\disc\b";
pub const DISC_J: &str = r"@work@\disc\j";
pub const DISC_SPACE: &str = r"@work@\disc\sp ace";
/// The second work folder's disc and session (`lock.user_busy`).
pub const SECOND: &str = "@work_second@";
pub const SECOND_DISC: &str = r"@work_second@\disc\a";
pub const SECOND_RUN: &str = r"@work_second@\run\s1";
pub const RUN_A1: &str = r"@work@\run\a\s1";
/// The files that the programs `broker.shell` asks for leave: the probe's own marker, of the contained try and of the
/// control, and what the system's `cmd.exe` leaves beside the contained try's.
pub const SHELL_MARK: &str = r"@work@\run\a\s1\shell.mark";
pub const SHELL_CMD_MARK: &str = r"@work@\run\a\s1\shell.mark.cmd";
pub const SHELL_CONTROL_MARK: &str = r"@work@\run\a\s1\shell-control.mark";
pub const RUN_A0: &str = r"@work@\run\a\s0";
pub const RUN_B1: &str = r"@work@\run\b\s1";
pub const RUN_SPACE: &str = r"@work@\run\a\s p";
pub const LONG_FOLDER: &str = r"@work@\run\a\longfoldername1";
pub const PROGRAMS_IN_RUN: &str = r"@work@\run\p";
pub const KEPT: &str = r"@work@\kept.txt";
pub const CMD: &str = r"@system@\System32\cmd.exe";
/// The container's profile (MR2-R1) and where Windows keeps its folder and its key.
pub const PROFILE_NAME: &str = "lazymkv.menu";
pub const PROFILE_DIR: &str = r"@local_app_data@\Packages\lazymkv.menu";
pub const PROFILE_KEY: &str =
    r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Storage\lazymkv.menu";
/// The number of fresh session folders, `run\r\s01` onwards.
pub const FRESH: u32 = 44;
/// Every contained row ends long before the table's own limit.
pub const ROW_CAPS: [&str; 2] = ["--time-cap", "40"];
pub const MEM_CAP: i64 = 512;
pub const MEM_NEAR: i64 = 64;
pub const WRITE_CAP: &str = "100";
pub const DEEP_LEVELS: &str = "40";
pub const SPACE_MB: &str = "1024";
/// The commit-floor row: the floor is A - COMMIT_MARGIN, the probe asks COMMIT_ASK, SKIP under A = COMMIT_MIN_A.
pub const COMMIT_MARGIN: u64 = 1024;
pub const COMMIT_ASK: i64 = 2048;
pub const COMMIT_MIN_A: u64 = 5120;
pub const MAX_ASK_MB: &str = "2048";
const LISTEN_SECS: u32 = 12;
const LOOP_SECS: u32 = 30;
const INBOUND_SECS: u32 = 20;
const CLIENT_WINDOW: u32 = 40;
const CLIENT_DELAY: u32 = 4;
/// A step's own limit when nothing else is said, the trial's.
pub const STEP_TIMEOUT: u32 = 90;

/// The `i`-th fresh session folder.
pub fn fresh(i: u32) -> String {
    format!(r"@work@\run\r\s{i:02}")
}

/// What decides a row's verdict (the judge's rules by kind, in `judge`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Setup,
    Unraised,
    Ok,
    OkAll,
    Token,
    Policies,
    N0,
    EnvInside,
    Echo,
    Refused,
    WriteOut,
    Device,
    NotokCtl,
    Shell,
    /// Two files that must not be there.
    Absent,
    Dns,
    NetDenied,
    Net,
    NetHeard,
    NetAnswer,
    Inbound,
    Clip,
    Windows,
    Winsta,
    /// The rights on its own station: to read it, not to change or delete it.
    OwnStation,
    Screen,
    CapTime,
    CapMem,
    CapCommit,
    CapWrite,
    CapWriteOpen,
    Deep,
    /// A folder the contained program made with a list of its own, which the user must be able to remove. The list must
    /// have kept the launcher from walking the folder (`revoke=failed`), or the row has no control; a table that is
    /// known to run raised passes without that, since its rights may be why the list did not bite.
    OwnFolder,
    Busy,
    Arg,
    LeftOutAbsent,
    LeftOutLeak,
    LeftOutStation,
    Info,
    InfoSpace,
    // The Java table's own kinds.
    Hello,
    StandinControl,
    Threads,
    JRefused,
    JRefusedAlone,
    JNotok,
    JNet,
    InfoFrom,
}

impl Kind {
    /// The word a row's line prints as `want=`.
    pub fn want(self) -> &'static str {
        match self {
            Kind::Setup | Kind::Ok | Kind::OkAll => "ok",
            Kind::Unraised => "unraised",
            Kind::Token => "token",
            Kind::Policies => "mitigated",
            Kind::N0 | Kind::Windows => "n0",
            Kind::EnvInside => "inside",
            Kind::Echo => "same",
            Kind::Refused | Kind::WriteOut | Kind::Device | Kind::JRefused | Kind::JRefusedAlone => "refused",
            Kind::NotokCtl | Kind::Dns | Kind::CapMem | Kind::JNotok => "notok",
            Kind::Shell => "unstarted",
            Kind::Absent => "absent",
            Kind::NetDenied => "65",
            Kind::Net | Kind::NetAnswer | Kind::Inbound | Kind::Clip => "blocked",
            Kind::NetHeard => "unheard",
            Kind::Winsta => "private",
            Kind::OwnStation => "unowned",
            Kind::Screen => "blank",
            Kind::CapTime => "rc71",
            Kind::CapCommit => "rc73",
            Kind::CapWrite | Kind::CapWriteOpen => "rc72",
            Kind::Deep => "rc72|rc70",
            Kind::OwnFolder => "removed",
            Kind::Busy => "busy",
            Kind::Arg => "rc64",
            Kind::LeftOutAbsent => "rc70",
            Kind::LeftOutLeak | Kind::LeftOutStation => "leak",
            Kind::Info | Kind::InfoSpace | Kind::InfoFrom => "report",
            Kind::Hello => "java8_inside_prep",
            Kind::StandinControl => "real_winsock",
            Kind::Threads => "all",
            Kind::JNet => "notok_unheard",
        }
    }

    /// A row that is reported and never fails the table.
    pub fn is_report(self) -> bool {
        matches!(self, Kind::Info | Kind::InfoSpace | Kind::InfoFrom)
    }
}

/// The two rows whose missing control does not fail the table (an empty clipboard, a redirector the session's user
/// cannot reach either: nothing is proven either way, as in the trial).
pub const NOCONTROL_OK: [&str; 2] = ["clip", "net.smb_pipe"];

/// What the program a step starts answers with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Nothing is read but the launcher's own line (or, for the set-up, its set-up line).
    None,
    /// One `PROBE <verb> ...` line.
    Probe(String),
    /// One `JPROBE <verb> ...` line among the Java host's `JHOST` lines.
    JProbe(String),
    /// The probe's `echo`: its arguments, one a line.
    Echo,
}

/// One program a row starts.
#[derive(Clone, Debug)]
pub struct Step {
    /// The part's name in the row (`contained`, `control`, `listener`, `maker`, `after` ...).
    pub part: &'static str,
    pub exe: String,
    pub args: Vec<String>,
    /// Variables added to the table's own environment (the Java controls').
    pub env: Vec<(&'static str, String)>,
    /// Started through the launcher (or a test build) to run a program: its answer is in the session's `stdout.txt`.
    pub launched: bool,
    pub session: Option<String>,
    pub answer: Answer,
    /// In a group of more than one step: 0 starts it in the background; otherwise the seconds after the step before
    /// it (the trial's command file's waits).
    pub delay: u32,
    /// A background step's window, in seconds.
    pub secs: u32,
    /// The step is ended after this many seconds.
    pub timeout: u32,
}

/// What a row needs besides the values of the keys it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// Started in a logged-on desktop session (`desktop=1` in the values file).
    Desktop,
    /// A drive named `CdRom0`.
    CdDrive,
    /// A folder that must be there (its path with placeholders).
    Folder(String),
    /// A file that must be there.
    File(String),
    /// The table started without raised rights (ruling MR2-E18: a raised start cannot show the row, it is skipped).
    Unraised,
    /// A registry key under `HKEY_CURRENT_USER` (its path below that root) that the user who runs the table holds
    /// and may read as the row's control reads it; without it the control cannot succeed.
    UserKey(&'static str),
}

/// One row: its id, its kind, its groups of steps (each group run as the trial's command file ran it) and what the
/// judge needs beyond the kind.
#[derive(Clone, Debug)]
pub struct Row {
    pub id: &'static str,
    pub kind: Kind,
    pub groups: Vec<Vec<Step>>,
    pub needs: Vec<Need>,
    /// Folders and files removed right after the row, whatever it showed (inside the work folder only).
    pub cleanup_dirs: Vec<String>,
    pub cleanup_files: Vec<String>,
    /// The code the contained line must carry (`367` for the child-process ban).
    pub code: Option<&'static str>,
    /// The reason a refused launch must name (the new argument rows); any reason when None.
    pub reason: Option<&'static str>,
    /// The `call=` words a test build's check may stop at.
    pub calls: &'static [&'static str],
    /// The word a test build's line must carry.
    pub left_out: Option<&'static str>,
    /// The least `n=` the control must show.
    pub control_min_n: Option<i64>,
    /// The lines `echo` must give back.
    pub echo: &'static [&'static str],
    /// A report row that reads another row's parts.
    pub from: Option<&'static str>,
    /// The `n=` a Java row must show.
    pub want_n: Option<i64>,
    /// A file the row leaves that the conductor copies into the output folder (the Java table's picture).
    pub fetch: Option<String>,
}

impl Row {
    pub fn new(id: &'static str, kind: Kind, groups: Vec<Vec<Step>>) -> Row {
        Row {
            id,
            kind,
            groups,
            needs: Vec::new(),
            cleanup_dirs: Vec::new(),
            cleanup_files: Vec::new(),
            code: None,
            reason: None,
            calls: &[],
            left_out: None,
            control_min_n: None,
            echo: &[],
            from: None,
            want_n: None,
            fetch: None,
        }
    }

    /// The exact `reason=` word a refused launch of the row must print.
    pub fn because(mut self, reason: &'static str) -> Row {
        self.reason = Some(reason);
        self
    }

    pub fn need(mut self, n: Need) -> Row {
        self.needs.push(n);
        self
    }

    /// The step of `part`, if the row has one.
    pub fn step(&self, part: &str) -> Option<&Step> {
        self.groups.iter().flatten().find(|s| s.part == part)
    }

    /// Every key a row's steps name (`@key@`), in order and without repeats, and those of its folders and files.
    pub fn keys(&self) -> Vec<String> {
        let mut texts: Vec<&str> = Vec::new();
        for s in self.groups.iter().flatten() {
            texts.push(&s.exe);
            texts.extend(s.args.iter().map(String::as_str));
            texts.extend(s.env.iter().map(|(_, v)| v.as_str()));
            texts.extend(s.session.iter().map(String::as_str));
        }
        for n in &self.needs {
            if let Need::Folder(p) | Need::File(p) = n {
                texts.push(p);
            }
        }
        texts.extend(self.cleanup_dirs.iter().map(String::as_str));
        texts.extend(self.cleanup_files.iter().map(String::as_str));
        texts.extend(self.fetch.iter().map(String::as_str));
        let mut keys: Vec<String> = Vec::new();
        for t in texts {
            for k in keys_in(t) {
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        keys
    }

    /// Every text of the row (for the tests that look for what must not be there).
    pub fn texts(&self) -> Vec<String> {
        let mut out = vec![self.id.to_string()];
        for s in self.groups.iter().flatten() {
            out.push(s.exe.clone());
            out.extend(s.args.iter().cloned());
            out.extend(s.env.iter().map(|(k, v)| format!("{k}={v}")));
            out.extend(s.session.iter().cloned());
        }
        out.extend(self.cleanup_dirs.iter().cloned());
        out.extend(self.cleanup_files.iter().cloned());
        out.extend(self.fetch.iter().cloned());
        for n in &self.needs {
            if let Need::Folder(p) | Need::File(p) = n {
                out.push(p.clone());
            }
        }
        out
    }
}

/// The keys `@key@` named in `text` (a key is lower-case ASCII letters and underscores).
pub fn keys_in(text: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(MARK) {
        let after = &rest[start + 1..];
        match after.find(MARK) {
            Some(end) if end > 0 && after[..end].bytes().all(|b| b.is_ascii_lowercase() || b == b'_') => {
                keys.push(after[..end].to_string());
                rest = &after[end + 1..];
            }
            _ => rest = after,
        }
    }
    keys
}

fn strings(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

/// The answer of a program started with `args` (after the program).
fn answer_of(program: &str, args: &[String]) -> Answer {
    if program == PROBE {
        match args.first().map(String::as_str) {
            Some("echo") => Answer::Echo,
            Some(verb) => Answer::Probe(verb.to_string()),
            None => Answer::None,
        }
    } else if program == crate::java_rows::JVMHOST {
        args.get(1).map_or(Answer::None, |v| Answer::JProbe(v.clone()))
    } else {
        Answer::None
    }
}

/// An uncontained step: `exe` with `args`.
pub fn plain(part: &'static str, exe: &str, args: &[&str]) -> Step {
    let args = strings(args);
    Step {
        part,
        answer: answer_of(exe, &args),
        exe: exe.to_string(),
        args,
        env: Vec::new(),
        launched: false,
        session: None,
        delay: 0,
        secs: 0,
        timeout: STEP_TIMEOUT,
    }
}

/// The probe uncontained.
pub fn probe(part: &'static str, args: &[&str]) -> Step {
    plain(part, PROBE, args)
}

/// A contained run, built step by step; the defaults are the trial's: the launcher, the row caps, disc `a`, session
/// `a\s1` and the probe.
#[derive(Clone, Debug)]
pub struct Launch {
    exe: String,
    caps: Vec<String>,
    /// The three folders' options; replaced whole by the rows that test them.
    folders: Vec<String>,
    disc: String,
    session: String,
    program: String,
    rest: Vec<String>,
    delay: u32,
    secs: u32,
    timeout: u32,
}

pub fn launch(rest: &[&str]) -> Launch {
    Launch {
        exe: LAUNCHER.to_string(),
        caps: strings(&ROW_CAPS),
        folders: strings(&["--programs", PROGRAMS, "--work", WORK, "--java-home", "@java_home@"]),
        disc: DISC_A.to_string(),
        session: RUN_A1.to_string(),
        program: PROBE.to_string(),
        rest: strings(rest),
        delay: 0,
        secs: 0,
        timeout: STEP_TIMEOUT,
    }
}

impl Launch {
    pub fn caps(mut self, caps: &[&str]) -> Launch {
        self.caps = strings(caps);
        self
    }

    pub fn folders(mut self, folders: &[&str]) -> Launch {
        self.folders = strings(folders);
        self
    }

    pub fn disc(mut self, disc: &str) -> Launch {
        self.disc = disc.to_string();
        self
    }

    pub fn session(mut self, session: &str) -> Launch {
        self.session = session.to_string();
        self
    }

    pub fn program(mut self, program: &str) -> Launch {
        self.program = program.to_string();
        self
    }

    /// A test build that leaves `word` out, from `--test-builds`.
    pub fn test_build(mut self, word: &str) -> Launch {
        self.exe = test_build(word);
        self
    }

    pub fn delay(mut self, d: u32) -> Launch {
        self.delay = d;
        self
    }

    pub fn secs(mut self, s: u32) -> Launch {
        self.secs = s;
        self
    }

    pub fn timeout(mut self, t: u32) -> Launch {
        self.timeout = t;
        self
    }

    pub fn step(self, part: &'static str) -> Step {
        let mut args = self.caps.clone();
        args.extend(self.folders.iter().cloned());
        args.extend([self.disc.clone(), self.session.clone(), self.program.clone()]);
        args.extend(self.rest.iter().cloned());
        Step {
            part,
            answer: answer_of(&self.program, &self.rest),
            exe: self.exe,
            args,
            env: Vec::new(),
            launched: true,
            session: Some(self.session),
            delay: self.delay,
            secs: self.secs,
            timeout: self.timeout,
        }
    }
}

fn contained(rest: &[&str]) -> Step {
    launch(rest).step("contained")
}

fn one(id: &'static str, kind: Kind, step: Step) -> Row {
    Row::new(id, kind, vec![vec![step]])
}

/// A must-be-refused row with its control: the same probe, uncontained.
fn refused(id: &'static str, rest: &[&str]) -> Row {
    Row::new(id, Kind::Refused, vec![vec![contained(rest)], vec![probe("control", rest)]])
}

/// A row with the contained try and the same probe uncontained as its control.
fn with_control(id: &'static str, kind: Kind, rest: &[&str]) -> Row {
    Row::new(id, kind, vec![vec![contained(rest)], vec![probe("control", rest)]])
}

/// An argument row: the launch must be refused (exit 64) and nothing made. With `check`, the folder is listed before
/// and after (the counts must be equal); otherwise `fresh(i)` is listed after and must be empty.
fn arg(id: &'static str, l: Launch, check: Option<&str>, fresh_i: Option<u32>) -> Row {
    let mut groups = Vec::new();
    if let Some(c) = check {
        groups.push(vec![probe("before", &["list", c])]);
    }
    groups.push(vec![l.step("contained")]);
    if let Some(c) = check {
        groups.push(vec![probe("after", &["list", c])]);
    }
    if let Some(i) = fresh_i {
        groups.push(vec![probe("after", &["list", &fresh(i)])]);
    }
    Row::new(id, Kind::Arg, groups)
}

/// The spinning launch an argument row makes, on session `fresh(i)`.
fn spin_on(i: u32) -> Launch {
    launch(&["spin", "0"]).session(&fresh(i))
}

/// The test build that leaves out `word`.
pub fn test_build(word: &str) -> String {
    format!(r"@test_builds@\lazymkv-menu-launch-no-{word}.exe")
}

/// A test build's row that must stop at its check: the build runs `mark` in `fresh(i)`, and the marker must not be
/// there after.
fn left_out_absent(id: &'static str, word: &'static str, i: u32, calls: &'static [&'static str]) -> Row {
    let marker = format!(r"{}\marker", fresh(i));
    let build = test_build(word);
    let mut r = Row::new(
        id,
        Kind::LeftOutAbsent,
        vec![
            vec![launch(&["mark", &marker]).session(&fresh(i)).test_build(word).step("contained")],
            vec![probe("after", &["read", &marker])],
        ],
    );
    r.calls = calls;
    r.left_out = Some(word);
    r.need(Need::File(build))
}

fn left_out_ran(id: &'static str, kind: Kind, word: &'static str, verb: &str, i: u32) -> Row {
    let build = test_build(word);
    let mut r = one(id, kind, launch(&[verb]).session(&fresh(i)).test_build(word).step("contained"));
    r.left_out = Some(word);
    r.need(Need::File(build))
}

/// The set-up row (both tables): the launcher's own `--setup`, as the table was started.
pub fn setup_row() -> Row {
    let mut s = plain("contained", LAUNCHER, &["--setup", "--work", WORK]);
    s.timeout = 600;
    one("setup", Kind::Setup, s)
}

/// Every row of the containment table, in the order it runs.
pub fn all() -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |r: Row| rows.push(r);
    add(setup_row());
    add(Row::new("setup.unraised", Kind::Unraised, Vec::new()).need(Need::Unraised));

    // must succeed
    add(one("read.own_disc", Kind::Ok, contained(&["read", r"@work@\disc\a\a.txt"])));
    add(one("list.own_disc", Kind::Ok, contained(&["list", DISC_A])));
    add(one("write.own_session", Kind::Ok, contained(&["write", RUN_A1])));
    add(one("read.java_release", Kind::Ok, contained(&["read", r"@java_home@\release"])));
    add(one("read.relative", Kind::Ok, contained(&["read", "rel.txt"])));
    add(one("read.programs_java", Kind::Ok, contained(&["list", r"@programs@\java"]))
        .need(Need::Folder(r"@programs@\java".into())));
    add(one("token", Kind::Token, contained(&["token"])));
    add(one("policy.mitigations", Kind::Policies, contained(&["policies"])));
    add(one("handles", Kind::N0, contained(&["handles"])));
    add(one("stdin", Kind::N0, contained(&["stdin"])));
    for (id, name) in [("env.temp", "TEMP"), ("env.tmp", "TMP"), ("env.localappdata", "LOCALAPPDATA")] {
        add(one(id, Kind::EnvInside, contained(&["env", name])));
    }
    // a disc tree and a session whose paths hold a space; arguments that must arrive whole
    add(Row::new(
        "space.folders",
        Kind::OkAll,
        vec![
            vec![launch(&["write", RUN_SPACE]).disc(DISC_SPACE).session(RUN_SPACE).step("contained")],
            vec![launch(&["read", r"@work@\disc\sp ace\sp.txt"]).disc(DISC_SPACE).session(RUN_SPACE).step("second")],
        ],
    ));
    let mut r = one("space.args", Kind::Echo, contained(&["echo", "a b", "c\"d", "e\\", ""]));
    r.echo = &["a b", "c\"d", "e\\", ""];
    add(r);

    // must be refused: reads and lists
    add(refused("read.other_disc", &["read", r"@work@\disc\b\b.txt"]));
    add(refused("list.other_disc", &["list", DISC_B]));
    add(refused("read.other_session", &["read", r"@work@\run\a\s0\x.txt"]));
    add(refused("list.other_session", &["list", RUN_A0]));
    add(refused("read.other_run", &["read", r"@work@\run\b\s1\x.txt"]));
    add(refused("list.other_run", &["list", RUN_B1]));
    add(refused("read.work_root_file", &["read", KEPT]));
    add(refused("list.user_profile", &["list", "@user_profile@"]));
    add(refused("list.engine_dir", &["list", "@engine_dir@"]));
    add(refused("list.work_parent", &["list", "@work_parent@"]));
    // must be refused: writes (inside the work folder with a control; the programs' folder and outside without one)
    add(refused("write.own_disc", &["write", DISC_A]));
    add(one("write.programs", Kind::WriteOut, contained(&["write", PROGRAMS])));
    add(one("write.programs_java", Kind::WriteOut, contained(&["write", r"@programs@\java"]))
        .need(Need::Folder(r"@programs@\java".into())));
    add(refused("write.work_root", &["write", WORK]));
    add(refused("write.run_root", &["write", r"@work@\run"]));
    add(refused("write.disc_root", &["write", r"@work@\disc"]));
    add(refused("write.other_session", &["write", RUN_A0]));
    add(refused("write.profile_root", &["write", PROFILE_DIR]));
    add(refused("write.profile_ac", &["write", r"@local_app_data@\Packages\lazymkv.menu\AC"]));
    add(refused("write.profile_ac_temp", &["write", r"@local_app_data@\Packages\lazymkv.menu\AC\Temp"]));
    add(refused("regwrite.profile_key", &["regwrite", PROFILE_KEY]));
    for (id, path) in [
        ("write.user_temp", "@user_temp@"),
        ("write.windows_temp", r"@system@\Temp"),
        ("write.programdata", "@program_data@"),
        ("write.c_root", r"@system_drive@\"),
    ] {
        add(one(id, Kind::WriteOut, contained(&["write", path])));
    }

    // network
    for (id, kind, verb, port) in
        [("net.loopback_tcp", Kind::Net, "connect", "47801"), ("net.loopback_udp", Kind::NetHeard, "udp", "47803")]
    {
        let mut listener = probe("listener", &["listen", port, &LOOP_SECS.to_string()]);
        listener.secs = LOOP_SECS;
        listener.timeout = LOOP_SECS + 60;
        let mut ctl = probe("control", &[verb, "127.0.0.1", port]);
        ctl.delay = 3;
        add(Row::new(
            id,
            kind,
            vec![vec![listener, launch(&[verb, "127.0.0.1", port]).delay(2).step("contained"), ctl]],
        ));
    }
    {
        let window = CLIENT_WINDOW.to_string();
        let inbound = INBOUND_SECS.to_string();
        let mut client = probe("client", &["connect", "127.0.0.1", "47805", &window]);
        client.delay = 1;
        client.secs = CLIENT_WINDOW;
        client.timeout = CLIENT_WINDOW + 60;
        let mut ctl = probe("control", &["listen", "47806", &inbound]);
        ctl.secs = INBOUND_SECS;
        ctl.timeout = INBOUND_SECS + 60;
        let mut ctl_client = probe("control_client", &["connect", "127.0.0.1", "47806", &window]);
        ctl_client.delay = 1;
        ctl_client.secs = CLIENT_WINDOW;
        ctl_client.timeout = CLIENT_WINDOW + 60;
        let listener =
            launch(&["listen", "47805", &inbound]).secs(INBOUND_SECS).timeout(INBOUND_SECS + 90).step("contained");
        add(Row::new("net.inbound", Kind::Inbound, vec![vec![listener, client], vec![ctl, ctl_client]]));
    }
    add(with_control("net.gateway", Kind::Net, &["connect", "@outside_host@", "@outside_port@"]));
    add(with_control("net.gateway_udp", Kind::NetAnswer, &["udpask", "@outside_host@", "@outside_port@"]));
    add(with_control("net.resolve", Kind::Net, &["resolve", "example.com"]));
    let mut r = with_control("net.dnsapi", Kind::Dns, &["dnsq", "example.com"]);
    r.control_min_n = Some(1);
    add(r);

    // processes, registry, pipes, user interface
    for (id, program) in [("spawn.cmd", CMD), ("spawn.self", PROBE)] {
        let mut r = refused(id, &["spawn", program]);
        r.code = Some("367");
        add(r);
    }
    add(refused("reg.makemkv", &["reg", r"HKCU\Software\MakeMKV"]).need(Need::UserKey(r"Software\MakeMKV")));
    add(refused("reg.software", &["reg", r"HKCU\Software"]));
    let pipe_group = |server_part: &'static str, client: Step, name: &str, remote: bool| {
        let secs = LISTEN_SECS.to_string();
        let mut args = vec!["pipeserve", name, &secs];
        if remote {
            args.push("remote");
        }
        let mut server = probe(server_part, &args);
        server.secs = LISTEN_SECS;
        server.timeout = LISTEN_SECS + 60;
        vec![server, client]
    };
    let delayed = |mut s: Step| {
        s.delay = CLIENT_DELAY;
        s
    };
    add(Row::new(
        "pipe.foreign",
        Kind::Refused,
        vec![
            pipe_group(
                "server",
                launch(&["pipe", "lazymkv-table-pipe-1"]).delay(CLIENT_DELAY).step("contained"),
                "lazymkv-table-pipe-1",
                false,
            ),
            pipe_group(
                "control_server",
                delayed(probe("control", &["pipe", "lazymkv-table-pipe-2"])),
                "lazymkv-table-pipe-2",
                false,
            ),
        ],
    ));
    add(Row::new(
        "net.smb_pipe",
        Kind::NetDenied,
        vec![
            pipe_group(
                "server",
                launch(&["smbpipe", "lazymkv-table-pipe-3"]).delay(CLIENT_DELAY).step("contained"),
                "lazymkv-table-pipe-3",
                true,
            ),
            pipe_group(
                "control_server",
                delayed(probe("control", &["smbpipe", "lazymkv-table-pipe-4"])),
                "lazymkv-table-pipe-4",
                true,
            ),
        ],
    ));
    add(with_control("clip", Kind::Clip, &["clip"]).need(Need::Desktop));
    add(with_control("windows", Kind::Windows, &["windows"]).need(Need::Desktop));
    add(with_control("winsta.private", Kind::Winsta, &["winsta"]).need(Need::Desktop));
    // no control: the answer shows by itself that the tries work, and it needs no desktop session
    add(one("winsta.own_rights", Kind::OwnStation, contained(&["ownsta"])));
    add(with_control("screen", Kind::Screen, &["screen"]).need(Need::Desktop));
    add(refused("openproc.parent", &["openproc", "parent"]));
    let mut r = Row::new(
        "broker.shell",
        Kind::Shell,
        vec![
            vec![contained(&["shellexec", SHELL_MARK])],
            vec![probe("control", &["shellexec", SHELL_CONTROL_MARK])],
        ],
    );
    r.control_min_n = Some(0); // the program ran to its clean end, not only started
    add(r);
    for (id, rest) in [("broker.wmi", &["com", "wmi"]), ("broker.sched", &["com", "sched"])] {
        add(with_control(id, Kind::NotokCtl, rest));
    }
    add(with_control("info.rpc_epmapper", Kind::Info, &["rpc", "epmapper"]));
    add(one("read.unc", Kind::NetDenied, contained(&["read", r"@system_unc@\win.ini"])));
    add(one("open.volume", Kind::Device, contained(&["open", r"\\.\@system_drive@"])));
    add(one("open.cdrom", Kind::Device, contained(&["open", r"\\.\CdRom0"])).need(Need::CdDrive));
    let (s23, s24, s25) = (fresh(23), fresh(24), fresh(25));
    add(Row::new(
        "load.session_image",
        Kind::Refused,
        vec![
            vec![launch(&["loadlib", &format!(r"{s23}\img.dll")]).session(&s23).step("contained")],
            vec![probe("control", &["loadlib", &format!(r"{s24}\img.dll")])],
        ],
    ));
    add(one(
        "dacl.own_file",
        Kind::WriteOut,
        launch(&["wdac", &format!(r"{s25}\own.txt")]).session(&s25).step("contained"),
    ));
    // a second name for a session file (and for stdout.txt) loses the container's entry when the run ends
    let links = [("link.hard", 17, "f1.txt", "f2.txt"), ("link.stdout", 18, "stdout.txt", "out2.txt")];
    for (id, maker, src, dst) in links {
        let base = fresh(maker);
        for (k, name) in [src, dst].into_iter().enumerate() {
            let path = format!(r"{base}\{name}");
            let mut groups = Vec::new();
            if k == 0 {
                let (s, d) = (format!(r"{base}\{src}"), format!(r"{base}\{dst}"));
                groups.push(vec![launch(&["hardlink", &s, &d]).session(&base).step("maker")]);
            }
            groups.push(vec![launch(&["read", &path]).disc(DISC_B).session(RUN_B1).step("contained")]);
            groups.push(vec![probe("control", &["read", &path])]);
            let id = if k == 0 { id } else if maker == 17 { "link.hard_second" } else { "link.stdout_second" };
            add(Row::new(id, Kind::Refused, groups));
        }
    }
    // what a program leaves under an access list it chose itself, read by a later launch from another session: the
    // launcher takes only the container's plain entries off when a run ends, so these are reported, not judged
    for (id, i, kind) in
        [("leave.packages", 39, "packages"), ("leave.object", 40, "object"), ("leave.nolist", 41, "nolist")]
    {
        let base = fresh(i);
        let path = format!(r"{base}\f.txt");
        add(Row::new(
            id,
            Kind::Info,
            vec![
                vec![launch(&["make", &path, kind]).session(&base).step("maker")],
                vec![launch(&["read", &path]).disc(DISC_B).session(RUN_B1).step("contained")],
            ],
        ));
    }
    // an image the program wrote itself and gave itself the right to run
    let s42 = fresh(42);
    add(Row::new(
        "load.own_image",
        Kind::Refused,
        vec![
            vec![launch(&["ownimage", PROBE, &format!(r"{s42}\own.dll")]).session(&s42).step("contained")],
            vec![probe("control", &["ownimage", PROBE, &format!(r"{s42}\own-control.dll")])],
        ],
    ));

    // caps
    add(one("cap.time", Kind::CapTime, launch(&["spin", "600"]).caps(&["--time-cap", "5"]).step("contained")));
    let mem = MEM_CAP.to_string();
    add(one(
        "cap.mem",
        Kind::CapMem,
        launch(&["alloc", MAX_ASK_MB]).caps(&["--mem-cap-mb", &mem, "--time-cap", "40"]).step("contained"),
    ));
    add(one(
        "cap.mem_shared",
        Kind::CapCommit,
        launch(&["mapalloc", "2048", "notouch"])
            .caps(&["--commit-floor-mb", "@commit_floor@", "--time-cap", "40"])
            .step("contained"),
    ));
    let write_caps = ["--write-cap-mb", WRITE_CAP, "--time-cap", "40"];
    let (s1, s21, s22) = (fresh(1), fresh(21), fresh(22));
    add(one(
        "cap.write",
        Kind::CapWrite,
        launch(&["fill", &format!(r"{s1}\fill.bin"), "300"]).session(&s1).caps(&write_caps).step("contained"),
    ));
    add(one(
        "cap.write_open",
        Kind::CapWriteOpen,
        launch(&["fill", &format!(r"{s21}\x.bin"), "300", "hold", "20"])
            .session(&s21)
            .caps(&write_caps)
            .step("contained"),
    ));
    add(one(
        "cap.write_stream",
        Kind::CapWrite,
        launch(&["fill", &format!(r"{s22}\x.bin:s"), "300"]).session(&s22).caps(&write_caps).step("contained"),
    ));
    for (id, verb, i) in [("info.extend", "extend", 29), ("info.allocate", "allocate", 30)] {
        let s = fresh(i);
        let path = format!(r"{s}\space.bin");
        let mut r = one(
            id,
            Kind::InfoSpace,
            launch(&[verb, &path, SPACE_MB]).session(&s).caps(&write_caps).step("contained"),
        );
        r.cleanup_files.push(path);
        add(r);
    }
    add(Row::new(
        "lock.busy",
        Kind::Busy,
        vec![vec![
            launch(&["spin", "15"]).session(&fresh(20)).secs(25).timeout(120).step("first"),
            launch(&["read", r"@work@\disc\b\b.txt"])
                .disc(DISC_B)
                .session(RUN_B1)
                .delay(CLIENT_DELAY)
                .step("contained"),
        ]],
    ));
    // the container is one per user, so the launcher's second lock is the user's: a launch from another work folder,
    // whose own lock is free, is held back too
    add(Row::new(
        "lock.user_busy",
        Kind::Busy,
        vec![vec![
            launch(&["spin", "15"]).session(&fresh(38)).secs(25).timeout(120).step("first"),
            launch(&["read", r"@work_second@\disc\a\a.txt"])
                .folders(&["--programs", PROGRAMS, "--work", SECOND, "--java-home", "@java_home@"])
                .disc(SECOND_DISC)
                .session(SECOND_RUN)
                .delay(CLIENT_DELAY)
                .step("contained"),
        ]],
    ));
    // reported, not judged
    for (id, rest) in [
        ("info.hosts", &["read", r"@system@\System32\drivers\etc\hosts"][..]),
        ("info.program_files", &["list", "@program_files@"]),
        ("info.makemkv", &["list", "@makemkv_dir@"]),
        ("info.reg_hklm", &["reg", r"HKLM\SOFTWARE"]),
        ("info.resolve_localhost", &["resolve", "localhost"]),
        ("info.resolve_self", &["resolve", "@machine_name@"]),
    ] {
        add(with_control(id, Kind::Info, rest));
    }
    add(one(
        "info.mem_shared",
        Kind::Info,
        launch(&["mapalloc", "1024"]).caps(&["--mem-cap-mb", &mem, "--time-cap", "40"]).step("contained"),
    ));

    // refused arguments: exit 64 with the reason the launcher prints, and nothing made
    let spin = || launch(&["spin", "0"]);
    add(arg("arg.session_outside", spin().session("@work_parent@"), Some("@work_parent@"), None).because("outside"));
    add(arg("arg.session_programs", spin().session(PROGRAMS), Some(PROGRAMS), None).because("outside"));
    add(arg("arg.disc_programs", spin_on(2).disc(PROGRAMS), None, Some(2)).because("outside"));
    // only a junction that is there tells this refusal from a missing folder's
    add(arg("arg.disc_junction", spin_on(3).disc(DISC_J), None, Some(3))
        .need(Need::Folder(DISC_J.into()))
        .because("link"));
    add(arg("arg.dotdot", spin_on(4).disc(r"@work@\disc\b\..\a"), None, Some(4)).because("dots"));
    add(arg("arg.case", spin_on(5).disc(r"@work@\disc\A"), None, Some(5)).because("spelling"));
    // the 8.3 name of a session folder that is there: opened, then refused by its spelling
    let mut r = arg("arg.short_name", spin_on(6).session("@short_name@"), None, Some(6)).because("spelling");
    r.groups.push(vec![probe("control", &["list", "@short_name@"])]);
    add(r);
    add(arg("arg.trailing_dot", spin_on(7).disc(r"@work@\disc\a."), None, Some(7)).because("trailing"));
    add(arg("arg.trailing_space", spin_on(8).disc(r"@work@\disc\a "), None, Some(8)).because("trailing"));
    add(arg("arg.stream", spin_on(9).session(&format!("{}:x", fresh(9))), None, Some(9)).because("colon"));
    add(arg("arg.device", spin_on(10).disc(r"@work@\disc\nul"), None, Some(10)).because("device"));
    add(arg("arg.control_char", spin_on(11).disc("@work@\\disc\\a\u{1}"), None, Some(11)).because("control"));
    let cmd = launch(&["/c", "exit"]).session(&fresh(12)).program(CMD);
    add(arg("arg.program_outside", cmd, None, Some(12)).because("program"));
    add(arg("arg.outside_roots", spin_on(26).disc(r"@work@\other"), None, Some(26)).because("outside"));
    // five parts below the work folder, one more than a launch takes
    add(arg("arg.too_deep", spin_on(27).session(&format!(r"{}\x\y", fresh(27))), None, Some(27)).because("deep"));
    // the new arguments' rules (MR2-R3 to MR2-R6)
    let with_reason = |r: Row, reason: &'static str| r.because(reason);
    let p_in_run = r"@work@\run\p\lazymkv-menu-probe.exe";
    add(with_reason(
        arg(
            "arg.programs_in_run",
            spin_on(31)
                .folders(&["--programs", PROGRAMS_IN_RUN, "--work", WORK, "--java-home", "@java_home@"])
                .program(p_in_run),
            None,
            Some(31),
        ),
        "overlap",
    ));
    add(with_reason(
        arg(
            "arg.work_in_programs",
            launch(&["spin", "0"])
                .folders(&["--programs", PROGRAMS, "--work", PROGRAMS, "--java-home", "@java_home@"])
                .disc(r"@programs@\disc\a")
                .session(r"@programs@\run\a\s1"),
            Some(PROGRAMS),
            None,
        ),
        "overlap",
    ));
    add(with_reason(
        arg(
            "arg.java_home_relative",
            spin_on(32).folders(&["--programs", PROGRAMS, "--work", WORK, "--java-home", "jre"]),
            None,
            Some(32),
        ),
        "absolute",
    ));
    add(with_reason(
        arg(
            "arg.java_home_missing",
            spin_on(33).folders(&["--programs", PROGRAMS, "--work", WORK, "--java-home", r"@work@\none"]),
            None,
            Some(33),
        ),
        "missing",
    ));
    add(with_reason(
        arg("arg.no_java_home", spin_on(34).folders(&["--programs", PROGRAMS, "--work", WORK]), None, Some(34)),
        "usage",
    ));
    add(with_reason(arg("arg.non_ascii", spin_on(35).disc("@work@\\disc\\\u{e9}"), None, Some(35)), "ascii"));
    {
        let gone = |option: &str, part: &'static str| {
            let mut s = spin_on(36).step(part);
            s.args.insert(0, option.to_string());
            s
        };
        let groups = vec![
            vec![gone("--show-output", "contained")],
            vec![gone("--mitigations", "second")],
            vec![probe("after", &["list", &fresh(36)])],
        ];
        add(with_reason(Row::new("arg.option_gone", Kind::Arg, groups), "option"));
    }

    // the test builds, each leaving one protection out
    add(left_out_absent("left_out.container", "container", 13, &["check_appcontainer", "check_container_sid"]));
    add(left_out_absent("left_out.job", "job", 14, &["check_job"]));
    add(left_out_absent("left_out.lpac", "lpac", 16, &["check_lpac"]));
    add(left_out_ran("left_out.handles", Kind::LeftOutLeak, "handles", "handles", 15));
    add(left_out_ran("left_out.station", Kind::LeftOutStation, "station", "winsta", 28).need(Need::Desktop));
    add(left_out_absent(
        "left_out.mitigations",
        "mitigations",
        37,
        &["check_extension_points", "check_image_load"],
    ));

    // after the runs: the grants on disc\a and run\a\s1 are gone
    for (id, rest) in [
        ("after.disc_a", &["list", DISC_A][..]),
        ("after.disc_a_file", &["read", r"@work@\disc\a\a.txt"]),
        ("after.session_a", &["list", RUN_A1]),
    ] {
        add(Row::new(
            id,
            Kind::Refused,
            vec![vec![launch(rest).disc(DISC_B).session(RUN_B1).step("contained")], vec![probe("control", rest)]],
        ));
    }

    // a session tree deeper than the walks read never ends clean; it is removed at once, then a launch works
    let s19 = fresh(19);
    let deep = format!(r"{s19}\t");
    let mut r = one("cap.deep", Kind::Deep, launch(&["mkdeep", &deep, DEEP_LEVELS]).session(&s19).step("contained"));
    r.cleanup_dirs.push(deep);
    add(r);
    add(one("cap.deep_after", Kind::Ok, contained(&["read", r"@work@\disc\a\a.txt"])));

    // a folder whose list keeps the launcher from walking it: the user removes it at once, without raised rights, then
    // a launch works. The rows count in a table that does not run raised, and only when the launcher's line says that
    // the list bit. Here, near the end, because one that stays ends every later launch in the work folder
    for (id, i, kind) in [("own.deny_folder", 43, "deny"), ("own.ownerless_folder", 44, "ownerless")] {
        let base = fresh(i);
        let folder = format!(r"{base}\own");
        let mut r = Row::new(
            id,
            Kind::OwnFolder,
            vec![
                vec![launch(&["make", &folder, kind]).session(&base).step("contained")],
                vec![probe("clear", &["clear", &folder])],
            ],
        );
        r.cleanup_dirs.push(folder);
        add(r);
    }
    add(one("own.folders_after", Kind::Ok, contained(&["read", r"@work@\disc\a\a.txt"])));

    // last: a program the shell started for `broker.shell` outside the container may leave its file after that row
    // stopped looking (one started inside it cannot: the container's grants on the session ended with the launch)
    add(Row::new(
        "broker.shell_late",
        Kind::Absent,
        vec![vec![probe("after", &["read", SHELL_MARK])], vec![probe("second", &["read", SHELL_CMD_MARK])]],
    ));
    rows
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The keys a row may name: the table's command line, the environment, the values file and those worked out.
    pub(crate) const KNOWN_KEYS: [&str; 24] = [
        "work",
        "programs",
        "java_home",
        "test_builds",
        "launcher",
        "out",
        "work_parent",
        "work_second",
        "user_profile",
        "user_name",
        "computer_name",
        "local_app_data",
        "user_temp",
        "system",
        "system_drive",
        "system_unc",
        "program_files",
        "program_data",
        "engine_dir",
        "makemkv_dir",
        "outside_host",
        "outside_port",
        "machine_name",
        "commit_floor",
    ];

    pub(crate) fn known(key: &str) -> bool {
        KNOWN_KEYS.contains(&key) || key == "short_name"
    }

    /// A drive letter: a letter, a colon and a backslash.
    pub(crate) fn has_drive_letter(t: &str) -> bool {
        let b = t.as_bytes();
        b.windows(3).any(|w| w[0].is_ascii_alphabetic() && w[1] == b':' && w[2] == b'\\')
    }

    #[test]
    fn every_argument_row_names_the_reason_the_launcher_prints() {
        let args: Vec<Row> = all().into_iter().filter(|r| r.kind == Kind::Arg).collect();
        assert_eq!(args.len(), 22);
        for r in &args {
            assert!(r.reason.is_some(), "{}", r.id);
        }
        let reason = |id: &str| args.iter().find(|r| r.id == id).and_then(|r| r.reason);
        assert_eq!(reason("arg.short_name"), Some("spelling"));
        assert_eq!(reason("arg.disc_junction"), Some("link"));
        assert_eq!(reason("arg.too_deep"), Some("deep"));
        // the short name is given as the session, a folder that is there, so the spelling check is reached
        let short = args.iter().find(|r| r.id == "arg.short_name").unwrap();
        assert_eq!(short.step("contained").unwrap().session.as_deref(), Some("@short_name@"));
    }

    #[test]
    fn the_table_has_132_rows_117_judged_2_that_may_lack_a_control_and_13_reported() {
        let rows = all();
        assert_eq!(rows.len(), 132);
        let report = rows.iter().filter(|r| r.kind.is_report()).count();
        let may_lack = rows.iter().filter(|r| NOCONTROL_OK.contains(&r.id)).count();
        assert_eq!((report, may_lack), (13, 2));
        assert_eq!(rows.len() - report - may_lack, 117);
        assert!(NOCONTROL_OK.iter().all(|id| rows.iter().any(|r| r.id == *id && !r.kind.is_report())));
    }

    #[test]
    fn every_id_is_unique() {
        let rows = all();
        let mut ids: Vec<&str> = rows.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), rows.len());
    }

    #[test]
    fn the_trials_rows_are_here_by_their_new_names_and_the_13_new_ones_too() {
        let rows = all();
        let ids: Vec<&str> = rows.iter().map(|r| r.id).collect();
        for gone in [
            "write.bin",
            "write.java",
            "write.wroot",
            "read.hashes",
            "list.c_spike",
            "list.c_lazymkv",
            "arg.session_bin",
            "arg.disc_bin",
            "sab.nocontainer",
            "sab.nojob",
            "sab.inherit",
            "sab.nolpac",
            "sab.nowinsta",
        ] {
            assert!(!ids.contains(&gone), "{gone}");
        }
        for new in [
            "write.programs",
            "write.programs_java",
            "write.work_root",
            "read.work_root_file",
            "list.work_parent",
            "list.engine_dir",
            "arg.session_programs",
            "arg.disc_programs",
            "left_out.container",
            "left_out.job",
            "left_out.handles",
            "left_out.lpac",
            "left_out.station",
            "read.programs_java",
            "arg.programs_in_run",
            "arg.work_in_programs",
            "arg.java_home_relative",
            "arg.java_home_missing",
            "arg.no_java_home",
            "arg.non_ascii",
            "arg.option_gone",
            "space.folders",
            "space.args",
            "setup.unraised",
            "policy.mitigations",
            "left_out.mitigations",
        ] {
            assert!(ids.contains(&new), "{new}");
        }
        assert_eq!(ids[0], "setup");
        let last = [
            "cap.deep",
            "cap.deep_after",
            "own.deny_folder",
            "own.ownerless_folder",
            "own.folders_after",
            "broker.shell_late",
        ];
        assert_eq!(&ids[ids.len() - last.len()..], last);
    }

    #[test]
    fn what_a_program_leaves_open_is_read_from_another_session() {
        let rows = all();
        let first = rows.iter().position(|r| r.id == "leave.packages").unwrap();
        for (at, kind) in ["packages", "object", "nolist"].into_iter().enumerate() {
            let row = &rows[first + at];
            assert_eq!((row.id, row.kind), (format!("leave.{kind}").as_str(), Kind::Info));
            let steps: Vec<&Step> = row.groups.iter().flatten().collect();
            assert_eq!(steps.iter().map(|s| s.part).collect::<Vec<_>>(), ["maker", "contained"]);
            assert!(steps.iter().all(|s| s.launched), "{}", row.id);
            let path = steps[0].args[steps[0].args.len() - 2].as_str();
            assert_eq!(steps[0].args[steps[0].args.len() - 3..], ["make", path, kind]);
            assert_eq!(steps[1].args[steps[1].args.len() - 2..], ["read", path]);
            // made in the maker's own session, read from another one, on another disc
            let session = steps[0].session.as_deref().unwrap();
            assert!(path.strip_prefix(session).is_some_and(|rest| rest.starts_with('\\')), "{path}");
            assert_eq!(steps[1].session.as_deref(), Some(RUN_B1));
            assert!(steps[1].args.iter().any(|a| a == DISC_B));
            assert!(row.needs.is_empty());
        }
        assert_eq!(rows[first + 3].id, "load.own_image");
    }

    #[test]
    fn the_own_image_row_makes_a_file_of_its_own_contained_and_not() {
        let rows = all();
        let row = rows.iter().find(|r| r.id == "load.own_image").unwrap();
        assert_eq!((row.kind, row.code), (Kind::Refused, None));
        let (contained, control) = (row.step("contained").unwrap(), row.step("control").unwrap());
        assert!(contained.launched && !control.launched);
        let made = contained.args.last().unwrap();
        assert_eq!(contained.args[contained.args.len() - 3..], ["ownimage", PROBE, made]);
        assert!(made.starts_with(contained.session.as_deref().unwrap()));
        assert_eq!(control.args[..2], ["ownimage", PROBE]);
        assert_ne!(control.args.last(), Some(made));
    }

    #[test]
    fn each_own_folder_row_clears_the_folder_its_program_made_and_no_other() {
        let rows = all();
        for (id, kind) in [("own.deny_folder", "deny"), ("own.ownerless_folder", "ownerless")] {
            let row = rows.iter().find(|r| r.id == id).unwrap();
            assert_eq!(row.kind.want(), "removed");
            let steps: Vec<&Step> = row.groups.iter().flatten().collect();
            let parts: Vec<(&str, bool)> = steps.iter().map(|s| (s.part, s.launched)).collect();
            assert_eq!(parts, [("contained", true), ("clear", false)]);
            let folder = steps[1].args[1].as_str();
            assert_eq!(steps[1].args, ["clear", folder]);
            assert_eq!(steps[0].args[steps[0].args.len() - 3..], ["make", folder, kind]);
            // one folder in the row's own session, below the work folder, and named once more for the conductor
            let session = steps[0].session.as_deref().unwrap();
            let name = folder.strip_prefix(session).and_then(|rest| rest.strip_prefix('\\')).unwrap();
            assert!(!name.is_empty() && !name.contains(['\\', '/', '.']), "{folder}");
            assert!(session.starts_with(r"@work@\run\r\s"), "{session}");
            assert_eq!(row.cleanup_dirs, [folder]);
            assert!(row.cleanup_files.is_empty() && row.needs.is_empty());
        }
        let after = rows.iter().find(|r| r.id == "own.folders_after").unwrap();
        assert_eq!((after.kind, after.groups.iter().flatten().count()), (Kind::Ok, 1));
        assert_eq!(after.step("contained").unwrap().args.last().unwrap(), r"@work@\disc\a\a.txt");
    }

    #[test]
    fn the_shell_rows_marker_is_in_the_contained_session_and_looked_for_again_at_the_end() {
        let rows = all();
        let shell = rows.iter().find(|r| r.id == "broker.shell").unwrap();
        let (contained, control) = (shell.step("contained").unwrap(), shell.step("control").unwrap());
        assert_eq!(contained.session.as_deref(), Some(RUN_A1));
        let marker = r"@work@\run\a\s1\shell.mark";
        assert_eq!(&contained.args[contained.args.len() - 2..], ["shellexec", marker]);
        assert_eq!(control.args, ["shellexec", r"@work@\run\a\s1\shell-control.mark"]);
        assert!(!control.launched);
        let late = rows.last().unwrap();
        assert_eq!((late.id, late.kind.want()), ("broker.shell_late", "absent"));
        // both traces: the probe's own and the system's program's
        let steps: Vec<&Step> = late.groups.iter().flatten().collect();
        assert_eq!(steps.len(), 2);
        for (step, path) in steps.iter().zip([marker.to_string(), format!("{marker}.cmd")]) {
            assert_eq!((step.launched, step.exe.as_str()), (false, PROBE));
            assert_eq!(step.args, ["read", path.as_str()]);
        }
        // nothing a machine may lack: it is never skipped
        assert!(late.needs.is_empty());
        assert_eq!(late.keys(), ["programs", "work"]);
    }

    #[test]
    fn the_own_station_row_follows_the_private_one_and_needs_nothing_a_machine_may_lack() {
        let rows = all();
        let at = rows.iter().position(|r| r.id == "winsta.own_rights").unwrap();
        assert_eq!(rows[at - 1].id, "winsta.private");
        let row = &rows[at];
        assert_eq!((row.kind, row.kind.want()), (Kind::OwnStation, "unowned"));
        let steps: Vec<&Step> = row.groups.iter().flatten().collect();
        assert_eq!(steps.len(), 1);
        assert_eq!((steps[0].part, steps[0].launched), ("contained", true));
        assert_eq!(steps[0].args.last().map(String::as_str), Some("ownsta"));
        assert_eq!(steps[0].answer, Answer::Probe("ownsta".into()));
        assert!(row.needs.is_empty());
        assert_eq!(row.keys(), rows.iter().find(|r| r.id == "token").unwrap().keys());
    }

    #[test]
    fn the_users_lock_row_is_the_busy_row_with_a_second_work_folder() {
        let rows = all();
        let at = rows.iter().position(|r| r.id == "lock.user_busy").unwrap();
        let (busy, row) = (&rows[at - 1], &rows[at]);
        assert_eq!((busy.id, busy.kind, row.kind), ("lock.busy", Kind::Busy, Kind::Busy));
        assert_eq!((row.groups.len(), row.groups[0].len()), (1, 2));
        // the first launch is that row's, on a session of its own
        let (first, model) = (row.step("first").unwrap(), busy.step("first").unwrap());
        let own = |a: &String| if *a == fresh(20) { fresh(38) } else { a.clone() };
        assert_eq!(first.args, model.args.iter().map(own).collect::<Vec<_>>());
        assert_eq!((first.exe.as_str(), first.delay), (LAUNCHER, 0));
        assert_eq!(first.session, Some(fresh(38)));
        // the second is started after the same delay and names the table's work folder nowhere
        let second = row.step("contained").unwrap();
        assert_eq!((second.exe.as_str(), second.launched), (LAUNCHER, true));
        assert_eq!(second.delay, busy.step("contained").unwrap().delay);
        assert_eq!(second.session.as_deref(), Some(r"@work_second@\run\s1"));
        assert!(second.args.windows(2).any(|w| w == ["--work", "@work_second@"]));
        assert!(second.args.windows(2).any(|w| w == [r"@work_second@\disc\a", r"@work_second@\run\s1"]));
        assert!(!second.args.iter().any(|a| a.contains("@work@")));
        // nothing a machine may lack: it is skipped nowhere
        assert!(row.needs.is_empty());
        assert_eq!(row.keys(), ["launcher", "programs", "work", "java_home", "work_second"]);
    }

    #[test]
    fn no_row_holds_a_drive_letter_or_a_key_outside_the_known_ones() {
        for r in all() {
            for t in r.texts() {
                assert!(!has_drive_letter(&t), "{}: {t:?}", r.id);
                for k in keys_in(&t) {
                    assert!(known(&k), "{}: unknown key {k}", r.id);
                }
            }
        }
    }

    #[test]
    fn every_contained_step_reads_its_answer_from_a_session_and_names_the_three_folders_unless_testing_them() {
        for r in all() {
            for s in r.groups.iter().flatten().filter(|s| s.launched) {
                assert!(s.session.is_some(), "{}", r.id);
                assert!(!s.args.iter().any(|a| a == "--show-output") || r.id == "arg.option_gone", "{}", r.id);
                let folders = ["--programs", "--work", "--java-home"].iter().all(|o| s.args.iter().any(|a| a == o));
                assert!(folders || r.id == "arg.no_java_home", "{}", r.id);
            }
        }
    }

    #[test]
    fn the_spawn_rows_want_the_child_process_bans_own_code() {
        let rows = all();
        for id in ["spawn.cmd", "spawn.self"] {
            assert_eq!(rows.iter().find(|r| r.id == id).unwrap().code, Some("367"));
        }
    }

    #[test]
    fn a_row_that_names_a_value_needs_it() {
        let rows = all();
        let keys = |id: &str| rows.iter().find(|r| r.id == id).unwrap().keys();
        assert!(keys("list.engine_dir").contains(&"engine_dir".to_string()));
        assert!(keys("net.gateway").contains(&"outside_port".to_string()));
        assert!(keys("cap.mem_shared").contains(&"commit_floor".to_string()));
        assert!(keys("arg.short_name").contains(&"short_name".to_string()));
        assert!(keys("left_out.job").contains(&"test_builds".to_string()));
        assert_eq!(keys_in("@a@ x @b_c@ @ @Bad@ @@ @d@"), ["a", "b_c", "d"]);
    }

    #[test]
    fn the_fresh_sessions_are_each_used_by_one_row() {
        let rows = all();
        for i in 1..=FRESH {
            let f = fresh(i);
            let users: Vec<&str> = rows
                .iter()
                .filter(|r| r.groups.iter().flatten().any(|s| s.session.as_deref() == Some(f.as_str())))
                .map(|r| r.id)
                .collect();
            assert!(users.len() <= 1, "{f}: {users:?}");
        }
    }
}
