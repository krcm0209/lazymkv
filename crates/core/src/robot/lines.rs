//! The per-line reader of makemkvcon output (PIPE-10, design part 5.3, spec 9.4). The whole-text `robot::parse` still
//! reads the finished scan for the planner. No I/O (RP19).

use super::{message, split_fields, Drive, Message, Scan};
use crate::disc::TitleSource;
use crate::job::FailureClass;

/// Which makemkvcon call the lines come from (design part 5.3, PIPE-10). Def: T5. Use: T13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// The drive listing, `info disc:9999`.
    DriveList,
    /// A scan of one disc, `info disc:N`.
    Scan,
    /// A rip of one planned title: its index in the scan and how the index guard recognises it again.
    Rip { index: u32, source: TitleSource },
    /// The whole-disc copy, `backup` (phase 3 PR 6, T36-R6). Only this call sets the `copy_*` fields of the summary.
    Backup,
}

/// What one line tells the driver at once (design part 5.3). Def: T5. Use: T13.
#[derive(Clone, Debug, PartialEq)]
pub enum LineEvent {
    /// A `PRGV` line: the share of the running operation that is done, `total / max`. `gets_ready` is true while that
    /// operation is one of `GETTING_READY`, so the share is none of the work that the call is for. `moved` is true when
    /// its three numbers differ from the `PRGV` line before it, and for the first one (T35-R5). Def: T5; T35 adds
    /// `moved`. Use: T13, T35.
    Progress { fraction: f64, gets_ready: bool, moved: bool },
    /// A `MSG:2003` line: MakeMKV printed a read error. One per line. Def: T35. Use: T35.
    ReadError,
    /// The index guard failed at the saving message (spec 6.2 step 6).
    IndexMismatch,
    /// One of spec 9.4's licence and key messages.
    Licence { code: u32, text: String },
    /// `MSG:1009`: MakeMKV rejected the profile.
    ProfileRejected { text: String },
}

/// What a whole run said (design part 5.3, spec 9.4). Def: T5. Use: T13, T23.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunSummary {
    /// The `N.N.N` after "MakeMKV v" in the first `MSG:1005`.
    pub version: Option<String>,
    /// `MSG:3344` appeared: MakeMKV used a Java runtime.
    pub java: bool,
    /// The text of the first `MSG:1009`.
    pub profile_rejected: Option<String>,
    /// The first licence or key message: Some exactly when `classed` is of class `Licence`.
    pub licence: Option<Message>,
    /// `MSG:5050` appeared: MakeMKV runs in its free trial. That fails nothing (the set-up's plan, SU-R3).
    pub trial: bool,
    /// The first message whose code `MESSAGE_CLASSES` names, with its class (T35-R4). Def: T35. Use: T35.
    pub classed: Option<(FailureClass, Message)>,
    /// The index guard's verdict: None until a rip's saving message, then whether the planned title kept its index.
    pub index_guard: Option<bool>,
    /// `MSG:2003` appeared.
    pub read_errors: bool,
    /// `MSG:2019` appeared.
    pub write_error: bool,
    /// `MSG:3032` appeared: MakeMKV says the drive's region does not match the disc's. It prints that also for discs it
    /// then reads, so it fails nothing: it only explains a scan that failed.
    pub region_mismatch: bool,
    /// Every `MSG:4047`, a forced-track removal.
    pub removed: Vec<Message>,
    /// A `MSG:5005` or `MSG:5036` reported exactly one title saved.
    pub title_saved: bool,
    /// A `MSG:5003`, `MSG:5004` or `MSG:5037` appeared.
    pub title_failed: bool,
    /// `MSG:5011` was followed by a `TCOUNT` line.
    pub scan_complete: bool,
    /// A `MSG:5070` or `MSG:5079` appeared in a copy (T36-R6). Set only while reading `Call::Backup`.
    pub copy_done: bool,
    /// A `MSG:5069` appeared in a copy. Set only while reading `Call::Backup`.
    pub copy_failed: bool,
    /// A `MSG:5079` appeared in a copy: it is done, with hash errors. Set only while reading `Call::Backup`.
    pub copy_hash_errors: bool,
    /// Every `DRV` line's fields, in order.
    pub drives: Vec<Drive>,
}

impl RunSummary {
    /// A copy ended well: it printed `MSG:5070` or `MSG:5079` and no `MSG:5069` (T36-R6).
    pub fn copy_complete(&self) -> bool {
        self.copy_done && !self.copy_failed
    }
}

/// Spec 9.4's licence and key messages: today the rows of `MESSAGE_CLASSES`, each of class `Licence`, which
/// `LineReader` reports as `LineEvent::Licence`. Def: T5. Use: T5, T35.
pub const LICENCE_CODES: [u32; 5] = [5021, 5052, 5053, 5055, 5095];

/// The MakeMKV message codes with the failure class each one gives (T35-R4). A scan fails with the class, and a rip
/// too unless it is `Licence`, so a new row needs no other change. Def: T35. Use: T35.
pub const MESSAGE_CLASSES: [(u32, FailureClass); 5] = [
    (5021, FailureClass::Licence),
    (5052, FailureClass::Licence),
    (5053, FailureClass::Licence),
    (5055, FailureClass::Licence),
    (5095, FailureClass::Licence),
];

/// The message that the free trial runs, with the days that are left. It has no row in `MESSAGE_CLASSES`, since a disc
/// is read in the trial as with a key (`RunSummary::trial`; the set-up's plan, SU-R3).
pub const TRIAL_RUNNING: u32 = 5050;

/// The codes of the operations, each named by a `PRGT` line, in which a call only gets ready: "Scanning CD-ROM devices"
/// (5018), "Opening Blu-ray disc" (3404) and "Opening DVD disc" (3100). `PRGV` counts from nothing in each operation of
/// a call. Every other operation counts as the work itself, so that a MakeMKV with other numbers still shows how far
/// it is.
const GETTING_READY: [u32; 3] = [5018, 3404, 3100];

/// The message that the drive's region does not match the disc's. It has no row in `MESSAGE_CLASSES`: MakeMKV prints
/// it also for discs it then reads (`RunSummary::region_mismatch`).
pub const REGION_MISMATCH: u32 = 3032;

/// The class `MESSAGE_CLASSES` gives `code`, or None when the table does not name it (T35-R4). Def: T35. Use: T35.
pub fn message_class(code: u32) -> Option<FailureClass> {
    MESSAGE_CLASSES.iter().find(|(row, _)| *row == code).map(|(_, class)| *class)
}

/// A title a Blu-ray rip call added with `3307` or `3308`: its file, its number there, and whether a later `3309`
/// skipped it (spec 6.2 step 6; T45-E12).
struct AddedTitle {
    name: String,
    number: u32,
    skipped: bool,
}

/// The per-line reader (PIPE-10); holds a scratch `Scan` so `robot::message` builds each Message. Def: T5. Use: T13.
pub struct LineReader {
    call: Call,
    scratch: Scan,
    summary: RunSummary,
    seen_version: bool,
    seen_5011: bool,
    /// The titles a Blu-ray rip call added before the verdict, in line order (T45-E12).
    added: Vec<AddedTitle>,
    /// A Blu-ray rip call printed a `3307` or `3308` with no readable number before the verdict (T45-E14).
    unnumbered: bool,
    /// The `3028` lines of a DVD rip seen before the verdict.
    counted: u32,
    /// The DVD title number the guard read from the line it trusts.
    recorded: Option<u32>,
    verdict_fixed: bool,
    /// The newest `PRGT` line named one of `GETTING_READY`.
    gets_ready: bool,
    /// The three numbers of the last `PRGV` line read, to tell whether the next one moved (T35-R5).
    last_progress: Option<[u64; 3]>,
}

impl LineReader {
    /// A reader for one `makemkvcon` call, with nothing read yet (design part 5.3, PIPE-10). Def: T5. Use: T13.
    pub fn new(call: Call) -> LineReader {
        LineReader {
            call,
            scratch: Scan::default(),
            summary: RunSummary::default(),
            seen_version: false,
            seen_5011: false,
            added: Vec::new(),
            unnumbered: false,
            counted: 0,
            recorded: None,
            verdict_fixed: false,
            gets_ready: false,
            last_progress: None,
        }
    }

    /// Reads one line, with or without its "\n" or "\r\n" and a leading byte order mark, and returns what it tells the
    /// driver at once (design part 5.3, PIPE-10). A malformed line and a kind not named there are skipped. Def: T5.
    /// Use: T13.
    pub fn feed(&mut self, line: &str) -> Vec<LineEvent> {
        let line = line.strip_suffix('\n').unwrap_or(line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        let Some((kind, rest)) = line.split_once(':') else {
            return Vec::new();
        };
        match kind {
            "DRV" => {
                self.summary.drives.push(split_fields(rest));
                Vec::new()
            }
            "TCOUNT" => {
                self.summary.scan_complete = self.seen_5011;
                Vec::new()
            }
            "PRGT" => {
                let code = split_fields(rest).first().and_then(|code| code.parse().ok());
                self.gets_ready = code.is_some_and(|code: u32| GETTING_READY.contains(&code));
                Vec::new()
            }
            "PRGV" => self.on_progress(rest).into_iter().collect(),
            "MSG" => {
                if message(&mut self.scratch, &split_fields(rest)).is_err() {
                    return Vec::new();
                }
                match self.scratch.messages.pop() {
                    Some(message) => self.on_message(message),
                    None => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// Ends the run and returns what it said (design part 5.3, spec 9.4). Def: T5. Use: T13.
    pub fn finish(self) -> RunSummary {
        self.summary
    }

    /// A `PRGV` line's `[current, total, max]` as `total / max`, only when all three are numbers and `max` is above 0.
    /// It has moved when its three numbers differ from the last `PRGV` line with three numbers (T35-R5).
    fn on_progress(&mut self, rest: &str) -> Option<LineEvent> {
        let fields = split_fields(rest);
        let [current, total, max, ..] = fields.as_slice() else {
            return None;
        };
        let numbers = [current.parse::<u64>().ok()?, total.parse::<u64>().ok()?, max.parse::<u64>().ok()?];
        let moved = self.last_progress != Some(numbers);
        self.last_progress = Some(numbers);
        let [_, total, max] = numbers;
        let gets_ready = self.gets_ready;
        (max > 0).then(|| LineEvent::Progress { fraction: total as f64 / max as f64, gets_ready, moved })
    }

    /// One `MSG` line, by its code. A code not named here has no effect (PIPE-14: `5010` on the drive listing among
    /// them). The first message `MESSAGE_CLASSES` names is kept with its class (T35-R4).
    fn on_message(&mut self, message: Message) -> Vec<LineEvent> {
        let mut events = Vec::new();
        if let (None, Some(class)) = (&self.summary.classed, message_class(message.code)) {
            if class == FailureClass::Licence {
                self.summary.licence = Some(message.clone());
            }
            self.summary.classed = Some((class, message.clone()));
        }
        match message.code {
            1005 => {
                if !self.seen_version {
                    self.seen_version = true;
                    self.summary.version = version_of(&message);
                }
            }
            3344 => self.summary.java = true,
            1009 => {
                self.summary.profile_rejected.get_or_insert_with(|| message.text.clone());
                events.push(LineEvent::ProfileRejected { text: message.text });
            }
            code if message_class(code) == Some(FailureClass::Licence) => {
                events.push(LineEvent::Licence { code, text: message.text });
            }
            2003 => {
                self.summary.read_errors = true;
                events.push(LineEvent::ReadError);
            }
            2019 => self.summary.write_error = true,
            TRIAL_RUNNING => self.summary.trial = true,
            REGION_MISMATCH => self.summary.region_mismatch = true,
            4047 => self.summary.removed.push(message),
            5005 | 5036 => {
                if message.params.first().map(String::as_str) == Some("1") {
                    self.summary.title_saved = true;
                }
            }
            5003 | 5004 | 5037 => self.summary.title_failed = true,
            5011 => self.seen_5011 = true,
            5069 | 5070 | 5079 if self.call == Call::Backup => match message.code {
                5069 => self.summary.copy_failed = true,
                5070 => self.summary.copy_done = true,
                _ => {
                    self.summary.copy_done = true;
                    self.summary.copy_hash_errors = true;
                }
            },
            3307 | 3308 => self.note_file_title(&message),
            3309 => self.note_skipped_title(&message),
            3028 => self.note_dvd_title(&message),
            5014 | 5015 => events.extend(self.fix_verdict()),
            _ => {}
        }
        events
    }

    /// `3307` or `3308` on a Blu-ray rip: keeps the title it added. A line with no readable number leaves the list
    /// impossible to number, so the verdict will be a mismatch. Lines after the verdict are ignored (spec 6.2 step 6;
    /// T45-E12, T45-E14).
    fn note_file_title(&mut self, message: &Message) {
        let Call::Rip { source: TitleSource::File { .. }, .. } = &self.call else {
            return;
        };
        if self.verdict_fixed {
            return;
        }
        let number = message.params.get(1).and_then(|number| number.parse().ok());
        match (message.params.first(), number) {
            (Some(name), Some(number)) => self.added.push(AddedTitle { name: name.clone(), number, skipped: false }),
            _ => self.unnumbered = true,
        }
    }

    /// `3309`: MakeMKV dropped an added title named by its first parameter, the first of that name not yet skipped, so
    /// those after it move down one (spec 6.2 step 6; T45-E12, T45-E14). A file not added changes nothing, as does any
    /// `3309` outside a Blu-ray rip.
    fn note_skipped_title(&mut self, message: &Message) {
        if self.verdict_fixed {
            return;
        }
        let name = message.params.first();
        if let Some(title) = self.added.iter_mut().find(|title| !title.skipped && name == Some(&title.name)) {
            title.skipped = true;
        }
    }

    /// The index the file `name` has among the titles kept: the number of the first title added under that name, less
    /// the skipped titles numbered below it (T45-E12). None when it was never added or was itself skipped, and when an
    /// added title had no readable number (T45-E14).
    fn kept_index(&self, name: &str) -> Option<u32> {
        if self.unnumbered {
            return None;
        }
        let planned = self.added.iter().find(|title| title.name == name).filter(|title| !title.skipped)?;
        let below = self.added.iter().filter(|title| title.skipped && title.number < planned.number).count();
        planned.number.checked_sub(u32::try_from(below).ok()?)
    }

    /// `3028` on a DVD rip: the (index + 1)-th line records the DVD title number it added.
    fn note_dvd_title(&mut self, message: &Message) {
        let Call::Rip { index, source: TitleSource::DvdTitle { .. } } = &self.call else {
            return;
        };
        if self.verdict_fixed {
            return;
        }
        if self.counted == *index {
            self.recorded = message.params.first().and_then(|number| number.trim().parse().ok());
        }
        self.counted = self.counted.saturating_add(1);
    }

    /// The first saving message, `5015` or `5014`, fixes the index guard's verdict (spec 6.2 step 6); later ones change
    /// nothing. Only a rip has a verdict. A mismatch is reported once, here.
    fn fix_verdict(&mut self) -> Option<LineEvent> {
        let Call::Rip { index, source } = &self.call else {
            return None;
        };
        if self.verdict_fixed {
            return None;
        }
        let kept = match source {
            TitleSource::File { name } => self.kept_index(name) == Some(*index),
            TitleSource::DvdTitle { number } => self.recorded == Some(*number),
            TitleSource::Unknown => false,
        };
        self.verdict_fixed = true;
        self.summary.index_guard = Some(kept);
        (!kept).then_some(LineEvent::IndexMismatch)
    }
}

/// The `N.N.N` of a `MSG:1005`: the run of non-space characters after "MakeMKV v" in the first parameter, else in the
/// text.
fn version_of(message: &Message) -> Option<String> {
    let first = message.params.first().map(String::as_str);
    first.into_iter().chain([message.text.as_str()]).find_map(version_after_prefix)
}

fn version_after_prefix(text: &str) -> Option<String> {
    let (_, rest) = text.split_once("MakeMKV v")?;
    let version: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
    (!version.is_empty()).then_some(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::TitleSource;
    use crate::robot::split_fields;

    /// The public Pan's Labyrinth UHD scan of `corpus/scenarios/disc-a-scan` (CRLF line ends).
    const DISC_A: &[u8] = include_bytes!("../../../../corpus/scenarios/disc-a-scan/scan.txt");

    /// A MSG line as makemkvcon writes it: code, flags 0, the parameter count, the text, the text again as the format,
    /// then each parameter quoted.
    fn msg(code: u32, text: &str, params: &[&str]) -> String {
        let quoted: String = params.iter().map(|p| format!(",\"{p}\"")).collect();
        format!("MSG:{code},0,{},\"{text}\",\"{text}\"{quoted}", params.len())
    }

    fn read<S: AsRef<str>>(call: Call, lines: &[S]) -> (Vec<LineEvent>, RunSummary) {
        let mut reader = LineReader::new(call);
        let mut events = Vec::new();
        for line in lines {
            events.extend(reader.feed(line.as_ref()));
        }
        (events, reader.finish())
    }

    fn rip_file(index: u32) -> Call {
        Call::Rip { index, source: TitleSource::File { name: "00800.mpls".to_string() } }
    }

    fn added(code: u32, file: &str, n: &str) -> String {
        msg(code, "File %1 was added as title #%2", &[file, n])
    }

    fn saving() -> String {
        msg(5015, "Saving all titles to MKV files", &[])
    }

    #[test]
    fn a_scan_is_complete_only_with_5011_followed_by_a_tcount_line() {
        let text = String::from_utf8_lossy(DISC_A);
        let lines: Vec<&str> = text.lines().collect();
        let (_, summary) = read(Call::Scan, &lines);
        assert!(summary.scan_complete);
        assert_eq!(summary.version.as_deref(), Some("2.0.0"));
        assert_eq!(summary.drives.len(), 16);
        assert_eq!(summary.drives[0][6], "D:");
        let without: Vec<&str> = lines.iter().copied().filter(|line| !line.starts_with("TCOUNT")).collect();
        assert!(!read(Call::Scan, &without).1.scan_complete);
        let reversed = ["TCOUNT:1".to_string(), msg(5011, "Operation successfully completed", &[])];
        assert!(!read(Call::Scan, &reversed).1.scan_complete);
    }

    fn done_5070() -> String {
        msg(5070, "Backup done", &[])
    }

    #[test]
    fn a_copy_is_done_at_5070_without_5069() {
        let (_, summary) = read(Call::Backup, &[msg(1005, "x", &[]), done_5070()]);
        assert!(summary.copy_done);
        assert!(!summary.copy_failed);
        assert!(!summary.copy_hash_errors);
        assert!(summary.copy_complete());
        assert!(!read(Call::Backup, &[msg(1005, "x", &[])]).1.copy_complete());
    }

    #[test]
    fn a_5079_is_a_done_copy_with_hash_errors() {
        let (_, summary) = read(Call::Backup, &[msg(5079, "Backup done with hash errors", &[])]);
        assert!(summary.copy_done);
        assert!(summary.copy_hash_errors);
        assert!(!summary.copy_failed);
        assert!(summary.copy_complete());
    }

    #[test]
    fn a_5069_fails_the_copy_whatever_else_it_printed() {
        let failed = msg(5069, "Backup failed", &[]);
        let (_, after) = read(Call::Backup, &[done_5070(), failed.clone()]);
        assert!(after.copy_done && after.copy_failed);
        assert!(!after.copy_complete());
        let (_, alone) = read(Call::Backup, &[failed]);
        assert!(alone.copy_failed);
        assert!(!alone.copy_complete());
    }

    #[test]
    fn a_scan_never_sets_the_copy_fields() {
        let (_, summary) = read(Call::Scan, &[done_5070(), msg(5079, "h", &[]), msg(5069, "f", &[])]);
        assert!(!summary.copy_done && !summary.copy_failed && !summary.copy_hash_errors);
        assert!(!summary.copy_complete());
        let (_, rip) = read(rip_file(0), &[done_5070()]);
        assert!(!rip.copy_done);
    }

    #[test]
    fn a_copy_reads_progress_and_read_errors_as_a_rip_does() {
        let lines = ["PRGV:10,20,100".to_string(), "PRGV:10,20,100".to_string(), msg(2003, "Error", &["a", "b", "c"])];
        let (copy_events, copy) = read(Call::Backup, &lines);
        let (rip_events, rip) = read(rip_file(0), &lines);
        assert_eq!(copy_events, rip_events);
        assert_eq!(
            copy_events,
            [
                LineEvent::Progress { fraction: 0.2, gets_ready: false, moved: true },
                LineEvent::Progress { fraction: 0.2, gets_ready: false, moved: false },
                LineEvent::ReadError,
            ]
        );
        assert!(copy.read_errors && rip.read_errors);
    }

    #[test]
    fn the_version_comes_from_msg_1005() {
        let line = msg(1005, "MakeMKV v1.17.0 win(x64-release) started", &["MakeMKV v1.17.0 win(x64-release)"]);
        assert_eq!(read(Call::DriveList, &[line]).1.version.as_deref(), Some("1.17.0"));
        assert_eq!(read(Call::DriveList, &[msg(1005, "started", &["something else"])]).1.version, None);
    }

    #[test]
    fn java_in_use_is_msg_3344() {
        let line = msg(3344, "Using Java runtime from %1", &["/opt/java/bin/java"]);
        assert!(read(Call::Scan, &[line]).1.java);
        assert!(!read(Call::Scan, &[msg(1005, "x", &[])]).1.java);
    }

    #[test]
    fn msg_3032_marks_the_region_and_has_no_class() {
        let line = msg(3032, "Region setting of drive does not match the region of disc", &[]);
        for call in [Call::Scan, rip_file(0), Call::Backup] {
            let (events, summary) = read(call, &[line.clone()]);
            assert!(events.is_empty());
            assert_eq!(summary, RunSummary { region_mismatch: true, ..RunSummary::default() });
        }
        assert_eq!(message_class(REGION_MISMATCH), None);
    }

    #[test]
    fn msg_1009_is_a_rejected_profile() {
        let (events, summary) = read(Call::Scan, &[msg(1009, "Profile parsing error: bad selection", &[])]);
        assert_eq!(events, vec![LineEvent::ProfileRejected { text: "Profile parsing error: bad selection".to_string() }]);
        assert_eq!(summary.profile_rejected.as_deref(), Some("Profile parsing error: bad selection"));
    }

    #[test]
    fn each_licence_code_is_reported() {
        assert_eq!(LICENCE_CODES, [5021, 5052, 5053, 5055, 5095]);
        for code in LICENCE_CODES {
            let (events, summary) = read(Call::Scan, &[msg(code, "key problem", &[])]);
            assert_eq!(events, vec![LineEvent::Licence { code, text: "key problem".to_string() }]);
            assert_eq!(summary.licence.map(|message| message.code), Some(code));
        }
    }

    /// SU-R3: 5050 says how many days of the free trial are left. It fails nothing.
    #[test]
    fn the_running_trial_is_no_licence_message() {
        let line = msg(5050, "Evaluation version, 30 day(s) out of 30 remaining", &[]);
        for call in [Call::DriveList, Call::Scan, rip_file(0), Call::Backup] {
            let (events, summary) = read(call, &[line.clone()]);
            assert!(events.is_empty());
            assert_eq!((&summary.licence, &summary.classed), (&None, &None));
            assert!(summary.trial);
        }
        assert_eq!(message_class(TRIAL_RUNNING), None);
        assert!(!read(Call::Scan, &[msg(5052, "Evaluation period has expired", &[])]).1.trial);
    }

    /// As MakeMKV 2.1.0 printed it on 2026-12-30 for a Blu-ray, without a key and with a trial that had not begun.
    #[test]
    fn a_blu_ray_without_a_key_is_a_licence_problem() {
        let lines = [msg(5053, "This functionality is shareware.", &[]), msg(5010, "Failed to open disc", &[])];
        let summary = read(Call::Scan, &lines).1;
        assert_eq!(summary.licence.map(|message| message.code), Some(5053));
        assert_eq!(summary.classed.map(|(class, _)| class), Some(FailureClass::Licence));
    }

    #[test]
    fn the_index_guard_passes_when_the_planned_file_keeps_its_index() {
        let (events, summary) = read(rip_file(0), &[added(3307, "00800.mpls", "0"), saving()]);
        assert!(events.is_empty());
        assert_eq!(summary.index_guard, Some(true));
        assert_eq!(read(Call::Scan, &[added(3307, "00800.mpls", "0"), saving()]).1.index_guard, None);
    }

    #[test]
    fn the_index_guard_fails_when_3307_moves_the_planned_file() {
        let (events, summary) = read(rip_file(0), &[added(3307, "00800.mpls", "1"), saving()]);
        assert_eq!(events, vec![LineEvent::IndexMismatch]);
        assert_eq!(summary.index_guard, Some(false));
    }

    #[test]
    fn the_angle_form_3308_counts_as_an_added_title() {
        assert_eq!(read(rip_file(0), &[added(3308, "00800.mpls", "0"), saving()]).1.index_guard, Some(true));
        let (events, summary) = read(rip_file(0), &[added(3308, "00800.mpls", "1"), saving()]);
        assert_eq!(events, vec![LineEvent::IndexMismatch]);
        assert_eq!(summary.index_guard, Some(false));
    }

    #[test]
    fn the_dvd_guard_compares_the_3028_title_number_as_a_number() {
        let call = Call::Rip { index: 1, source: TitleSource::DvdTitle { number: 3 } };
        let dvd = |second: &str| {
            vec![
                msg(3028, "Title #%1 was added (%2 cell(s), %3)", &["1", "19", "2:01:14"]),
                msg(3028, "Title #%1 was added (%2 cell(s), %3)", &[second, "25", "1:26:26"]),
                saving(),
            ]
        };
        let (events, summary) = read(call.clone(), &dvd("3"));
        assert!(events.is_empty());
        assert_eq!(summary.index_guard, Some(true));
        assert_eq!(read(call.clone(), &dvd("03")).1.index_guard, Some(true));
        let (events, summary) = read(call, &dvd("4"));
        assert_eq!(events, vec![LineEvent::IndexMismatch]);
        assert_eq!(summary.index_guard, Some(false));
    }

    fn skipped(name: &str, equal_to: &str) -> String {
        msg(3309, "Title %1 is equal to title %2 and was skipped", &[name, equal_to])
    }

    fn rip_of(index: u32, file: &str) -> Call {
        Call::Rip { index, source: TitleSource::File { name: file.to_string() } }
    }

    /// The `3307` lines of `files`, numbered from 0 in order.
    fn added_in_order(files: &[&str]) -> Vec<String> {
        files.iter().enumerate().map(|(n, file)| added(3307, file, &n.to_string())).collect()
    }

    /// Asserts that the rip call of `file` at `index` over `lines` ends with the index guard's verdict `kept`.
    fn assert_guard(lines: &[String], index: u32, file: &str, kept: bool) {
        let (events, summary) = read(rip_of(index, file), lines);
        let expected = if kept { Vec::new() } else { vec![LineEvent::IndexMismatch] };
        assert_eq!(events, expected, "index {index} {file}");
        assert_eq!(summary.index_guard, Some(kept), "index {index} {file}");
    }

    #[test]
    fn the_index_guard_counts_out_a_title_added_and_then_skipped() {
        let mut lines = added_in_order(&["00004.mpls", "00802.mpls", "00020.mpls", "00801.mpls", "00800.mpls"]);
        lines.push(skipped("00004.mpls", "00800.mpls"));
        lines.push(msg(5011, "Operation successfully completed", &[]));
        lines.push(saving());
        for (index, name) in (0..).zip(["00802.mpls", "00020.mpls", "00801.mpls", "00800.mpls"]) {
            assert_guard(&lines, index, name, true);
        }
        assert_guard(&lines, 4, "00800.mpls", false);
    }

    #[test]
    fn a_title_skipped_after_the_planned_file_shifts_nothing() {
        let mut lines = added_in_order(&["00800.mpls", "00004.mpls"]);
        lines.extend([skipped("00004.mpls", "00800.mpls"), saving()]);
        assert_guard(&lines, 0, "00800.mpls", true);
    }

    #[test]
    fn a_3309_for_a_file_never_added_shifts_nothing() {
        let mut lines = added_in_order(&["00852.mpls", "00851.mpls", "00140.mpls"]);
        lines.extend([skipped("00120.mpls", "00140.mpls"), saving()]);
        assert_guard(&lines, 1, "00851.mpls", true);
        assert_guard(&lines, 2, "00140.mpls", true);
    }

    #[test]
    fn two_titles_skipped_before_the_planned_file_shift_it_by_two() {
        let mut lines = added_in_order(&["00001.mpls", "00002.mpls", "00003.mpls", "00800.mpls"]);
        lines.extend([skipped("00001.mpls", "00800.mpls"), skipped("00003.mpls", "00800.mpls"), saving()]);
        assert_guard(&lines, 1, "00800.mpls", true);
        assert_guard(&lines, 0, "00002.mpls", true);
        assert_guard(&lines, 3, "00800.mpls", false);
        assert_guard(&lines, 1, "00002.mpls", false);
    }

    #[test]
    fn a_planned_file_that_is_itself_skipped_is_a_mismatch() {
        let mut lines = added_in_order(&["00004.mpls", "00800.mpls"]);
        lines.extend([skipped("00800.mpls", "00004.mpls"), saving()]);
        assert_guard(&lines, 1, "00800.mpls", false);
        assert_guard(&lines, 0, "00800.mpls", false);
    }

    #[test]
    fn a_3309_after_the_saving_message_changes_nothing() {
        let mut lines = added_in_order(&["00004.mpls", "00800.mpls"]);
        lines.extend([saving(), skipped("00004.mpls", "00800.mpls")]);
        assert_guard(&lines, 1, "00800.mpls", true);
    }

    #[test]
    fn a_skipped_name_is_matched_exactly() {
        let mut lines = added_in_order(&["00800.mpls", "00801.mpls"]);
        lines.extend([skipped("00800.mpls(1)", "00801.mpls"), saving()]);
        assert_guard(&lines, 1, "00801.mpls", true);
    }

    #[test]
    fn an_added_title_without_a_readable_number_is_a_mismatch() {
        let lines = [added(3307, "00800.mpls", "x"), added(3307, "00800.mpls", "0"), saving()];
        assert_guard(&lines, 0, "00800.mpls", false);
        let lines = [
            added(3307, "00004.mpls", "x"),
            added(3307, "00800.mpls", "1"),
            skipped("00004.mpls", "00800.mpls"),
            saving(),
        ];
        assert_guard(&lines, 1, "00800.mpls", false);
        assert_guard(&lines, 0, "00800.mpls", false);
        let lines = [added(3307, "00800.mpls", "0"), saving(), added(3307, "00004.mpls", "x")];
        assert_guard(&lines, 0, "00800.mpls", true);
        for code in [3307, 3308] {
            let no_number = msg(code, "File %1 was added as title", &["00004.mpls"]);
            let lines = [no_number, added(3307, "00800.mpls", "1"), saving()];
            assert_guard(&lines, 1, "00800.mpls", false);
            assert_guard(&lines, 0, "00800.mpls", false);
        }
    }

    #[test]
    fn two_skips_of_one_name_count_twice() {
        let mut lines = added_in_order(&["00004.mpls", "00802.mpls", "00004.mpls", "00800.mpls"]);
        lines.extend([skipped("00004.mpls", "00800.mpls"), skipped("00004.mpls", "00800.mpls"), saving()]);
        assert_guard(&lines, 1, "00800.mpls", true);
        assert_guard(&lines, 2, "00800.mpls", false);
        assert_guard(&lines, 0, "00802.mpls", true);
    }

    #[test]
    fn a_skipped_angle_title_added_by_3308_is_counted_out() {
        let lines = [
            added(3308, "00800.mpls(1)", "0"),
            added(3307, "00800.mpls", "1"),
            skipped("00800.mpls(1)", "00800.mpls"),
            saving(),
        ];
        assert_guard(&lines, 0, "00800.mpls", true);
        assert_guard(&lines, 1, "00800.mpls", false);
    }

    #[test]
    fn a_3309_does_nothing_to_the_dvd_guard() {
        let call = Call::Rip { index: 1, source: TitleSource::DvdTitle { number: 3 } };
        let lines = [
            msg(3028, "Title #%1 was added (%2 cell(s), %3)", &["1", "19", "2:01:14"]),
            msg(3028, "Title #%1 was added (%2 cell(s), %3)", &["3", "25", "1:26:26"]),
            skipped("1", "3"),
            saving(),
        ];
        let (events, summary) = read(call, &lines);
        assert!(events.is_empty());
        assert_eq!(summary.index_guard, Some(true));
    }

    #[test]
    fn a_missing_3307_before_the_saving_message_is_a_mismatch() {
        let (events, summary) = read(rip_file(0), &[saving(), added(3307, "00800.mpls", "0")]);
        assert_eq!(events, vec![LineEvent::IndexMismatch]);
        assert_eq!(summary.index_guard, Some(false));
    }

    #[test]
    fn the_guard_verdict_is_fixed_at_the_first_saving_message_5015_or_5014() {
        let plain = msg(5014, "Saving %1 titles into directory %2", &["1", "x"]);
        let (events, summary) = read(rip_file(0), &[added(3307, "00800.mpls", "0"), plain.clone(), saving()]);
        assert!(events.is_empty());
        assert_eq!(summary.index_guard, Some(true));
        let (events, summary) = read(rip_file(0), &[plain, added(3307, "00800.mpls", "0"), saving()]);
        assert_eq!(events, vec![LineEvent::IndexMismatch]);
        assert_eq!(summary.index_guard, Some(false));
    }

    #[test]
    fn a_5036_with_one_title_is_a_saved_title() {
        let saved = |code: u32, n: &str| read(rip_file(0), &[msg(code, "Copy complete. %1 titles saved.", &[n])]).1.title_saved;
        assert!(saved(5036, "1"));
        assert!(saved(5005, "1"));
        assert!(!saved(5036, "2"));
        assert!(!saved(5005, "0"));
    }

    #[test]
    fn msg_5003_or_5004_with_5037_is_a_failed_title() {
        let failed = |codes: &[u32]| {
            let lines: Vec<String> = codes.iter().map(|code| msg(*code, "failed", &["1"])).collect();
            read(rip_file(0), &lines).1.title_failed
        };
        assert!(failed(&[5003]));
        assert!(failed(&[5004, 5037]));
        assert!(!failed(&[5036]));
    }

    #[test]
    fn msgs_2003_and_2019_set_read_and_write_errors() {
        let read_error = msg(2003, "Error '%1' occurred while reading '%2' at offset '%3'", &["Scsi error", "BD-RE", "1048576"]);
        let summary = read(rip_file(0), &[read_error]).1;
        assert!(summary.read_errors && !summary.write_error);
        let summary = read(rip_file(0), &[msg(2019, "Error writing", &[])]).1;
        assert!(!summary.read_errors && summary.write_error);
    }

    #[test]
    fn msg_4047_is_kept_as_a_removal() {
        let line = msg(
            4047,
            "AV sync issue in stream %1 at %2 : %3",
            &["2", "0:00:00", "Forced subtitles track #2 turned out to be empty and was removed from output file"],
        );
        let summary = read(rip_file(0), &[line]).1;
        assert_eq!(summary.removed.len(), 1);
        assert_eq!(summary.removed[0].params[0], "2");
    }

    #[test]
    fn prgv_gives_total_over_max() {
        let (events, _) = read(rip_file(0), &["PRGV:10,32768,65536", "PRGV:0,0,0", "PRGV:x,1,2"]);
        assert_eq!(events, vec![LineEvent::Progress { fraction: 0.5, gets_ready: false, moved: true }]);
    }

    /// The lines of one call that works through `operations`: before each its `PRGT` line and a `PRGC` line, then
    /// `PRGV` lines with these totals of 100.
    fn operations(operations: &[(&str, &[u64])]) -> Vec<String> {
        let mut lines = Vec::new();
        for (named, totals) in operations {
            lines.extend([named.to_string(), "PRGC:3400,0,\"Processing AV clips\"".to_string()]);
            lines.extend(totals.iter().map(|total| format!("PRGV:0,{total},100")));
        }
        lines
    }

    /// Each `Progress` of `lines` as its share, whether the call only gets ready, and whether it moved.
    fn shares(call: Call, lines: &[String]) -> Vec<(f64, bool, bool)> {
        let share = |event| match event {
            LineEvent::Progress { fraction, gets_ready, moved } => (fraction, gets_ready, moved),
            other => panic!("expected Progress, got {other:?}"),
        };
        read(call, lines).0.into_iter().map(share).collect()
    }

    const LOOKS_FOR_DRIVES: &str = "PRGT:5018,0,\"Scanning CD-ROM devices\"";
    const OPENS_A_BLU_RAY: &str = "PRGT:3404,0,\"Opening Blu-ray disc\"";
    const OPENS_A_DVD: &str = "PRGT:3100,0,\"Opening DVD disc\"";
    const SAVES: &str = "PRGT:5024,0,\"Saving all titles to MKV files\"";
    const COPIES: &str = "PRGT:5047,0,\"Copying all files\"";

    #[test]
    fn a_rip_gets_ready_until_it_saves_whatever_the_disc() {
        for opens in [OPENS_A_BLU_RAY, OPENS_A_DVD] {
            let lines =
                operations(&[(LOOKS_FOR_DRIVES, &[0, 100, 0]), (opens, &[0, 14, 14, 97]), (SAVES, &[0, 0, 1, 100])]);
            assert_eq!(
                shares(rip_file(0), &lines),
                [
                    (0.0, true, true),
                    (1.0, true, true),
                    (0.0, true, true),
                    (0.0, true, false),
                    (0.14, true, true),
                    (0.14, true, false),
                    (0.97, true, true),
                    (0.0, false, true),
                    (0.0, false, false),
                    (0.01, false, true),
                    (1.0, false, true),
                ],
                "{opens}"
            );
        }
    }

    #[test]
    fn a_whole_disc_copy_gets_ready_until_it_copies() {
        let lines = operations(&[(LOOKS_FOR_DRIVES, &[100]), (OPENS_A_BLU_RAY, &[20]), (COPIES, &[0, 50])]);
        let expected = [(1.0, true, true), (0.2, true, true), (0.0, false, true), (0.5, false, true)];
        assert_eq!(shares(Call::Backup, &lines), expected);
    }

    /// A MakeMKV that gives its operations other numbers must still show how far it is.
    #[test]
    fn an_operation_with_an_unknown_code_is_the_work_itself() {
        let lines = operations(&[(LOOKS_FOR_DRIVES, &[100]), ("PRGT:9999,0,\"Something new\"", &[0, 30])]);
        let expected = [(1.0, true, true), (0.0, false, true), (0.3, false, true)];
        assert_eq!(shares(rip_file(0), &lines), expected);
    }

    #[test]
    fn progress_without_an_operation_is_the_work_itself() {
        let lines = ["PRGC:5018,0,\"Scanning CD-ROM devices\"".to_string(), "PRGV:0,30,100".to_string()];
        assert_eq!(shares(rip_file(0), &lines), [(0.3, false, true)]);
    }

    #[test]
    fn an_operation_that_does_not_read_is_the_work_itself() {
        for broken in ["PRGT:", "PRGT:x,0,\"Opening Blu-ray disc\"", "PRGT:-3404,0,\"Opening Blu-ray disc\""] {
            let lines = operations(&[(OPENS_A_BLU_RAY, &[20]), (broken, &[30])]);
            assert_eq!(shares(rip_file(0), &lines), [(0.2, true, true), (0.3, false, true)], "{broken}");
        }
    }

    #[test]
    fn every_row_of_the_message_table_is_a_licence_code_today() {
        assert_eq!(MESSAGE_CLASSES.map(|(code, _)| code), LICENCE_CODES);
        for (code, class) in MESSAGE_CLASSES {
            assert_eq!(class, FailureClass::Licence);
            assert_eq!(message_class(code), Some(FailureClass::Licence));
        }
    }

    #[test]
    fn no_code_is_in_two_rows_of_the_message_table() {
        let mut codes = MESSAGE_CLASSES.map(|(code, _)| code).to_vec();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), MESSAGE_CLASSES.len(), "a code is in two rows: {MESSAGE_CLASSES:?}");
    }

    #[test]
    fn a_code_outside_the_table_has_no_class() {
        for code in [2003, 2019, 5003, 0] {
            assert_eq!(message_class(code), None, "code {code}");
        }
    }

    #[test]
    fn the_first_classed_message_is_kept_with_its_class() {
        let lines = [msg(5052, "first key problem", &[]), msg(5021, "second key problem", &[])];
        let summary = read(Call::Scan, &lines).1;
        let first = Message { code: 5052, text: "first key problem".to_string(), params: Vec::new() };
        assert_eq!(summary.classed, Some((FailureClass::Licence, first.clone())));
        assert_eq!(summary.licence, Some(first));
        assert_eq!(read(Call::Scan, &[msg(2003, "read error", &[])]).1.classed, None);
    }

    #[test]
    fn a_prgv_line_with_the_numbers_of_the_one_before_has_not_moved() {
        let (events, _) = read(rip_file(0), &["PRGV:1,2,10", "PRGV:1,2,10", "PRGV:2,2,10"]);
        let progress = |moved| LineEvent::Progress { fraction: 0.2, gets_ready: false, moved };
        assert_eq!(events, vec![progress(true), progress(false), progress(true)]);
    }

    #[test]
    fn every_2003_line_gives_a_read_error_event() {
        let text = "Error '%1' occurred while reading '%2' at offset '%3'";
        let read_error = msg(2003, text, &["Scsi error", "BD-RE", "0"]);
        let (events, summary) = read(rip_file(0), &[read_error.clone(), read_error.clone(), read_error]);
        assert_eq!(events, vec![LineEvent::ReadError; 3]);
        assert!(summary.read_errors);
    }

    #[test]
    fn msg_5010_on_the_drive_listing_is_ignored() {
        let drv = r#"DRV:0,2,999,12,"BD-RE SYNTHETIC DRIVE 1.00 SERIAL","SYNTHETIC_MOVIE","tok0""#;
        let (events, summary) = read(Call::DriveList, &[drv.to_string(), msg(5010, "Failed to open disc", &[])]);
        assert!(events.is_empty());
        let fields = ["0", "2", "999", "12", "BD-RE SYNTHETIC DRIVE 1.00 SERIAL", "SYNTHETIC_MOVIE", "tok0"];
        assert_eq!(summary, RunSummary { drives: vec![fields.map(String::from).to_vec()], ..RunSummary::default() });
        assert_eq!(split_fields(&drv[4..]), summary.drives[0]);
    }

    #[test]
    fn a_line_with_its_newline_and_a_byte_order_mark_is_read() {
        let line = format!("\u{feff}{}\r\n", msg(1005, "x", &["MakeMKV v2.0.0 win(x64-release)"]));
        assert_eq!(read(Call::Scan, &[line]).1.version.as_deref(), Some("2.0.0"));
    }

    #[test]
    fn a_malformed_line_is_skipped() {
        let (events, summary) = read(Call::Scan, &["MSG:x,0,0", "no colon", "PRGV:1"]);
        assert!(events.is_empty());
        assert_eq!(summary, RunSummary::default());
    }
}
