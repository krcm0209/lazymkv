//! The launcher's one-line result and the words and codes it is made of.

#[cfg(any(windows, test))]
use std::io::Write;

/// The tail a test build puts on every line it prints: ` left_out=WORD`, or nothing in the real build.
pub fn left_out_tail(word: Option<&str>) -> String {
    word.map(|w| format!(" left_out={w}")).unwrap_or_default()
}

/// Exit code: the arguments were refused, nothing was made.
#[cfg(any(windows, test))]
pub const EXIT_REFUSED: i32 = 64;
/// Exit code: the session's folders could not be made, or a floor was under its limit.
#[cfg(any(windows, test))]
pub const EXIT_FOLDERS: i32 = 65;
/// Exit code: the containment could not be set up, or a failure came after the program ran.
pub const EXIT_SETUP: i32 = 70;
/// Exit code: the program was ended at the time cap.
#[cfg(any(windows, test))]
pub const EXIT_TIME: i32 = 71;
/// Exit code: the program was ended at the write cap.
#[cfg(any(windows, test))]
pub const EXIT_WRITE: i32 = 72;
/// Exit code: the program was ended at the commit floor.
#[cfg(any(windows, test))]
pub const EXIT_MEMORY: i32 = 73;

/// Why an argument or a placement is refused (`refused`, exit 64), or why nothing was started for lack of room
/// (`space` and `memory`, the two floors, `folders`, exit 65).
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Usage,
    Option,
    Length,
    Control,
    Ascii,
    Absolute,
    Colon,
    Character,
    Empty,
    Dots,
    Trailing,
    Device,
    Outside,
    Reserved,
    Deep,
    Missing,
    Link,
    NotFolder,
    Spelling,
    Program,
    Overlap,
    Space,
    Memory,
}

#[cfg(any(windows, test))]
impl Reason {
    /// The word the result line prints.
    pub fn word(self) -> &'static str {
        match self {
            Reason::Usage => "usage",
            Reason::Option => "option",
            Reason::Length => "length",
            Reason::Control => "control",
            Reason::Ascii => "ascii",
            Reason::Absolute => "absolute",
            Reason::Colon => "colon",
            Reason::Character => "character",
            Reason::Empty => "empty",
            Reason::Dots => "dots",
            Reason::Trailing => "trailing",
            Reason::Device => "device",
            Reason::Outside => "outside",
            Reason::Reserved => "reserved",
            Reason::Deep => "deep",
            Reason::Missing => "missing",
            Reason::Link => "link",
            Reason::NotFolder => "notfolder",
            Reason::Spelling => "spelling",
            Reason::Program => "program",
            Reason::Overlap => "overlap",
            Reason::Space => "space",
            Reason::Memory => "memory",
        }
    }

    /// True for the two floors, which end as `folders` (65); every other reason is a refusal (64).
    #[cfg(test)]
    pub fn is_floor(self) -> bool {
        matches!(self, Reason::Space | Reason::Memory)
    }
}

/// How the launcher ended.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Exit,
    Time,
    Write,
    Memory,
    Setup,
    Folders,
    Refused,
}

#[cfg(any(windows, test))]
impl Cause {
    pub fn word(self) -> &'static str {
        match self {
            Cause::Exit => "exit",
            Cause::Time => "time",
            Cause::Write => "write",
            Cause::Memory => "memory",
            Cause::Setup => "setup",
            Cause::Folders => "folders",
            Cause::Refused => "refused",
        }
    }
}

/// The one error type of every Windows call: the call's name and its error code.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub call: &'static str,
    pub error: u32,
}

/// Keeps the first failure of a run; the later ones are not recorded.
#[cfg(any(windows, test))]
#[derive(Debug, Default)]
pub struct Failures {
    first: Option<Failure>,
}

#[cfg(any(windows, test))]
impl Failures {
    pub fn note(&mut self, call: &'static str, error: u32) {
        if self.first.is_none() {
            self.first = Some(Failure { call, error });
        }
    }

    pub fn first(&self) -> Option<Failure> {
        self.first
    }
}

/// Every way out before the driver starts.
#[cfg(windows)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Refused(Reason),
    Folders(Reason),
    Setup(Failure),
}

/// Where the launch's window station came from: the line's last field.
#[cfg(any(windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationWord {
    /// The launch made it: the sign-in's station name was free.
    New,
    /// The name was taken, and the launch joined the station that held it: another program's, or one an earlier launch
    /// made and another program kept. Rarely a new one: when the holder ended between the launcher's two calls, the
    /// second made the station.
    Joined,
}

#[cfg(any(windows, test))]
impl StationWord {
    pub fn word(self) -> &'static str {
        match self {
            StationWord::New => "new",
            StationWord::Joined => "joined",
        }
    }
}

/// What the result line says.
#[cfg(any(windows, test))]
#[derive(Clone, Debug)]
pub struct Outcome {
    pub rc: u32,
    pub cause: Cause,
    /// Printed as `reason=` for `refused` and `folders`.
    pub reason: Option<Reason>,
    /// The first failure, printed as `call=` and `error=` where no reason is printed.
    pub failure: Option<Failure>,
    pub seconds: f64,
    pub peak_mb: u64,
    pub left: u64,
    /// The word of a test build that leaves one protection out.
    pub left_out: Option<&'static str>,
    pub program_rc: Option<u32>,
    pub ran: bool,
    pub floor: bool,
    pub tree: bool,
    pub revoke_failed: bool,
    pub status: Option<u32>,
    /// Printed as `station=`, the last field, from the moment the launch has its window station. None when it ended
    /// before that or could not get one, and in the test build that leaves the station out.
    pub station: Option<StationWord>,
}

#[cfg(any(windows, test))]
impl Outcome {
    /// An outcome with nothing set but its code and its cause.
    pub fn new(rc: u32, cause: Cause) -> Outcome {
        Outcome {
            rc,
            cause,
            reason: None,
            failure: None,
            seconds: 0.0,
            peak_mb: 0,
            left: 0,
            left_out: crate::LEFT_OUT,
            program_rc: None,
            ran: false,
            floor: false,
            tree: false,
            revoke_failed: false,
            status: None,
            station: None,
        }
    }

    /// A failure of the launcher's own that turns the result into `rc=70 cause=setup`, as the trial does: when the
    /// program `ran` and no `program_rc` is held yet, the result so far is kept as `program_rc` with `ran=1`; one
    /// already held (a write verdict's own code) is kept as it is. The removal of the grants and a panic take this
    /// whatever the cause; releasing the lock and a failure after the run only when the cause is not `setup`
    /// (`launcher_failed_unless_setup`).
    pub fn launcher_failed(&mut self, ran: bool) {
        if ran && self.program_rc.is_none() {
            self.program_rc = Some(self.rc);
            self.ran = true;
        }
        self.rc = EXIT_SETUP as u32;
        self.cause = Cause::Setup;
    }

    /// `launcher_failed`, but only when the cause is not already `setup`.
    pub fn launcher_failed_unless_setup(&mut self, ran: bool) {
        if self.cause != Cause::Setup {
            self.launcher_failed(ran);
        }
    }
}

/// Writes the result line, `SBRUN` first, a newline last, and nothing else.
#[cfg(any(windows, test))]
pub fn write(out: &mut dyn Write, o: &Outcome) -> std::io::Result<()> {
    let mut s = format!("SBRUN rc={} cause={}", o.rc, o.cause.word());
    match (o.reason, o.failure) {
        (Some(r), _) if matches!(o.cause, Cause::Refused | Cause::Folders) => {
            s.push_str(&format!(" reason={}", r.word()));
        }
        (_, Some(f)) => s.push_str(&format!(" call={} error={}", f.call, f.error)),
        _ => {}
    }
    s.push_str(&format!(" seconds={:.1} peak_mb={} left={}", o.seconds, o.peak_mb, o.left));
    s.push_str(&left_out_tail(o.left_out));
    if let Some(n) = o.program_rc {
        s.push_str(&format!(" program_rc={n}"));
        if o.ran {
            s.push_str(" ran=1");
        }
    }
    if o.floor {
        s.push_str(" floor=1");
    }
    if o.tree {
        s.push_str(" tree=1");
    }
    if o.revoke_failed {
        s.push_str(" revoke=failed");
    }
    if let Some(st) = o.status {
        s.push_str(&format!(" status=0x{st:08X}"));
    }
    if let Some(st) = o.station {
        s.push_str(&format!(" station={}", st.word()));
    }
    s.push('\n');
    out.write_all(s.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_of(o: &Outcome) -> String {
        let mut v = Vec::new();
        write(&mut v, o).unwrap();
        String::from_utf8(v).unwrap().trim_end().to_string()
    }

    #[test]
    fn a_removal_failure_after_a_write_verdict_keeps_the_programs_own_code() {
        let mut o = Outcome::new(EXIT_WRITE as u32, Cause::Write);
        o.program_rc = Some(3);
        o.launcher_failed(true);
        o.revoke_failed = true;
        assert_eq!(line_of(&o), "SBRUN rc=70 cause=setup seconds=0.0 peak_mb=0 left=0 program_rc=3 revoke=failed");
    }

    #[test]
    fn a_removal_failure_after_a_run_already_at_setup_says_it_ran() {
        let mut o = Outcome::new(EXIT_SETUP as u32, Cause::Setup);
        o.failure = Some(Failure { call: "x", error: 5 });
        o.launcher_failed(true);
        let want = "SBRUN rc=70 cause=setup call=x error=5 seconds=0.0 peak_mb=0 left=0 program_rc=70 ran=1";
        assert_eq!(line_of(&o), want);
    }

    #[test]
    fn a_launcher_failure_before_the_program_ran_adds_no_program_rc() {
        let mut o = Outcome::new(EXIT_FOLDERS as u32, Cause::Folders);
        o.launcher_failed(false);
        assert_eq!((o.rc, o.cause, o.program_rc, o.ran), (70, Cause::Setup, None, false));
    }

    #[test]
    fn a_lock_or_after_run_failure_leaves_a_setup_result_alone_and_turns_an_exit() {
        let mut o = Outcome::new(EXIT_SETUP as u32, Cause::Setup);
        o.launcher_failed_unless_setup(true);
        assert_eq!((o.program_rc, o.ran), (None, false));
        let mut o = Outcome::new(0, Cause::Exit);
        o.launcher_failed_unless_setup(true);
        assert_eq!((o.rc, o.cause, o.program_rc, o.ran), (70, Cause::Setup, Some(0), true));
    }

    fn line(o: &Outcome) -> String {
        let mut v = Vec::new();
        write(&mut v, o).unwrap();
        String::from_utf8(v).unwrap()
    }

    #[test]
    fn a_plain_exit() {
        let mut o = Outcome::new(0, Cause::Exit);
        o.seconds = 41.2;
        o.peak_mb = 340;
        assert_eq!(line(&o), "SBRUN rc=0 cause=exit seconds=41.2 peak_mb=340 left=0\n");
    }

    #[test]
    fn a_refusal_names_its_reason() {
        let mut o = Outcome::new(64, Cause::Refused);
        o.reason = Some(Reason::Ascii);
        assert_eq!(line(&o), "SBRUN rc=64 cause=refused reason=ascii seconds=0.0 peak_mb=0 left=0\n");
    }

    #[test]
    fn a_setup_failure_names_its_call_and_the_test_build_its_left_out_word() {
        let mut o = Outcome::new(70, Cause::Setup);
        o.failure = Some(Failure { call: "check_job", error: 0 });
        o.left_out = Some("job");
        assert_eq!(
            line(&o),
            "SBRUN rc=70 cause=setup call=check_job error=0 seconds=0.0 peak_mb=0 left=0 left_out=job\n"
        );
    }

    #[test]
    fn the_tail_of_a_test_build_names_its_word_and_the_real_build_has_none() {
        assert_eq!(left_out_tail(Some("lpac")), " left_out=lpac");
        assert_eq!(left_out_tail(None), "");
    }

    #[test]
    fn a_floor_is_a_folders_reason() {
        let mut o = Outcome::new(65, Cause::Folders);
        o.reason = Some(Reason::Memory);
        assert_eq!(line(&o), "SBRUN rc=65 cause=folders reason=memory seconds=0.0 peak_mb=0 left=0\n");
        assert!(Reason::Memory.is_floor() && Reason::Space.is_floor() && !Reason::Usage.is_floor());
    }

    #[test]
    fn the_tail_flags_come_in_their_order() {
        let mut o = Outcome::new(72, Cause::Write);
        o.seconds = 0.6;
        o.peak_mb = 12;
        o.floor = true;
        assert_eq!(line(&o), "SBRUN rc=72 cause=write seconds=0.6 peak_mb=12 left=0 floor=1\n");
        o.floor = false;
        o.program_rc = Some(0);
        o.tree = true;
        assert_eq!(line(&o), "SBRUN rc=72 cause=write seconds=0.6 peak_mb=12 left=0 program_rc=0 tree=1\n");
    }

    #[test]
    fn a_failure_after_the_run_keeps_the_first_call_and_all_the_flags() {
        let mut f = Failures::default();
        f.note("walk_depth", 111);
        f.note("TerminateJobObject", 5);
        let mut o = Outcome::new(70, Cause::Setup);
        o.failure = f.first();
        o.seconds = 3.0;
        o.peak_mb = 9;
        o.program_rc = Some(0);
        o.ran = true;
        o.revoke_failed = true;
        assert_eq!(
            line(&o),
            concat!(
                "SBRUN rc=70 cause=setup call=walk_depth error=111 seconds=3.0 peak_mb=9 left=0 ",
                "program_rc=0 ran=1 revoke=failed\n"
            )
        );
    }

    #[test]
    fn a_second_note_does_not_replace_the_first() {
        let mut f = Failures::default();
        assert_eq!(f.first(), None);
        f.note("a", 1);
        f.note("b", 2);
        assert_eq!(f.first(), Some(Failure { call: "a", error: 1 }));
    }

    #[test]
    fn a_crash_status_is_upper_case_hex_of_eight_digits() {
        let mut o = Outcome::new(3221225477, Cause::Exit);
        o.seconds = 1.0;
        o.peak_mb = 5;
        o.status = Some(0xC0000005);
        assert_eq!(line(&o), "SBRUN rc=3221225477 cause=exit seconds=1.0 peak_mb=5 left=0 status=0xC0000005\n");
        o.status = Some(0x1A);
        assert!(line(&o).ends_with(" status=0x0000001A\n"));
    }

    #[test]
    fn the_stations_word_is_the_last_field() {
        let mut o = Outcome::new(0, Cause::Exit);
        o.seconds = 1.0;
        o.peak_mb = 5;
        assert!(!line(&o).contains("station"), "{}", line(&o));
        o.station = Some(StationWord::New);
        assert_eq!(line(&o), "SBRUN rc=0 cause=exit seconds=1.0 peak_mb=5 left=0 station=new\n");
        o.station = Some(StationWord::Joined);
        assert_eq!(line(&o), "SBRUN rc=0 cause=exit seconds=1.0 peak_mb=5 left=0 station=joined\n");
        o.rc = 0xC0000005;
        o.status = Some(0xC0000005);
        let want = "SBRUN rc=3221225477 cause=exit seconds=1.0 peak_mb=5 left=0 status=0xC0000005 station=joined\n";
        assert_eq!(line(&o), want);
        o.station = Some(StationWord::New);
        assert!(line(&o).ends_with(" status=0xC0000005 station=new\n"), "{}", line(&o));
    }

    #[test]
    fn the_stations_word_stays_when_the_launch_fails_later() {
        let mut o = Outcome::new(EXIT_SETUP as u32, Cause::Setup);
        o.failure = Some(Failure { call: "check_lpac", error: 5 });
        o.station = Some(StationWord::Joined);
        let want = "SBRUN rc=70 cause=setup call=check_lpac error=5 seconds=0.0 peak_mb=0 left=0 station=joined\n";
        assert_eq!(line(&o), want);
        let mut o = Outcome::new(0, Cause::Exit);
        o.station = Some(StationWord::New);
        o.launcher_failed(true);
        o.revoke_failed = true;
        let want =
            "SBRUN rc=70 cause=setup seconds=0.0 peak_mb=0 left=0 program_rc=0 ran=1 revoke=failed station=new\n";
        assert_eq!(line(&o), want);
    }

    #[test]
    fn every_cause_has_its_word() {
        let all = [
            (Cause::Exit, "exit"),
            (Cause::Time, "time"),
            (Cause::Write, "write"),
            (Cause::Memory, "memory"),
            (Cause::Setup, "setup"),
            (Cause::Folders, "folders"),
            (Cause::Refused, "refused"),
        ];
        for (cause, word) in all {
            assert_eq!(cause.word(), word);
        }
    }

    #[test]
    fn every_reason_has_its_word() {
        let all = [
            (Reason::Usage, "usage"),
            (Reason::Option, "option"),
            (Reason::Length, "length"),
            (Reason::Control, "control"),
            (Reason::Ascii, "ascii"),
            (Reason::Absolute, "absolute"),
            (Reason::Colon, "colon"),
            (Reason::Character, "character"),
            (Reason::Empty, "empty"),
            (Reason::Dots, "dots"),
            (Reason::Trailing, "trailing"),
            (Reason::Device, "device"),
            (Reason::Outside, "outside"),
            (Reason::Reserved, "reserved"),
            (Reason::Deep, "deep"),
            (Reason::Missing, "missing"),
            (Reason::Link, "link"),
            (Reason::NotFolder, "notfolder"),
            (Reason::Spelling, "spelling"),
            (Reason::Program, "program"),
            (Reason::Overlap, "overlap"),
            (Reason::Space, "space"),
            (Reason::Memory, "memory"),
        ];
        for (r, w) in all {
            assert_eq!(r.word(), w);
        }
    }

    #[test]
    fn the_exit_codes_are_the_trials() {
        assert_eq!(
            [EXIT_REFUSED, EXIT_FOLDERS, EXIT_SETUP, EXIT_TIME, EXIT_WRITE, EXIT_MEMORY],
            [64, 65, 70, 71, 72, 73]
        );
    }
}
