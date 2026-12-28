//! The judge: from a row and what its steps printed to `PASS`, `FAIL`, `SKIP`, `NOCONTROL` or `REPORT`, and the words
//! of its line. Pure: it starts no process and reads no file; the conductor (and `judge` on a kept `raw.txt`) hands
//! it the steps' outputs, already with every private value written as its `@key@`.
//!
//! The judge never trusts a line it did not get whole. A launcher's output must be exactly one `SBRUN rc=` line made
//! of `key=value` words, with nothing on standard error; a contained program's answer is read from the session's
//! `stdout.txt` only when that line's cause says the program ran (`exit`, `time`, `write`, `memory`); the probe's
//! answer must be exactly one well-formed `PROBE <verb> ...` line (uncontained: on standard output, with standard
//! error empty), the Java probe's exactly one `JPROBE <verb> ...` line among the host's own lines. Anything else is
//! `got=noline` or `got=badline`, and a row that needs that answer is `FAIL`; so is a launcher whose exit code is not
//! its line's `rc=`, and a probe that broke off before it tried anything (`got=panic`). `SKIP` comes only from the
//! conductor, decided before anything of the row ran, and its line says what was lacking. A row that expects a
//! refusal and whose control did not succeed is `NOCONTROL`: it proves nothing, and fails the table but for the two
//! rows of `rows::NOCONTROL_OK`. So is a row of a folder that the launcher should not have been able to walk and did
//! walk, unless the table is known to run raised.
//!
//! Beside the rows, the launcher's lines say whether each launch made its window station (`station=new`) or joined the
//! sign-in's (`station=joined`). A table started with `--station` also fails when they do not fit its mode.

use std::collections::BTreeMap;

use crate::rows::{Answer, Kind, Need, Row, COMMIT_ASK, MEM_CAP, MEM_NEAR, NOCONTROL_OK};

/// What the conductor found of a contained program's `stdout.txt` after its launcher ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    /// The step was not a contained run.
    NotLaunched,
    /// The launcher said the program did not run, and there is no `stdout.txt` (it was removed before the launch).
    Absent,
    /// The launcher said the program did not run, and a `stdout.txt` is there (not read).
    Present,
    /// The program ran: the file's lines (an empty list for a file that is missing or empty).
    Lines(Vec<String>),
}

/// One step's outcome: its exit code (None when it did not start or was ended at its limit), its standard output's
/// and standard error's lines, and its `stdout.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepOut {
    pub rc: Option<i64>,
    pub out: Vec<String>,
    pub err: Vec<String>,
    pub file: FileState,
}

/// One row's outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowOut {
    /// Not run: the keys and things it lacked.
    Skipped(Vec<String>),
    /// Its steps by part, in the order they were recorded.
    Ran(Vec<(String, StepOut)>),
}

/// Which table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Containment,
    Java,
}

impl Table {
    pub fn word(self) -> &'static str {
        match self {
            Table::Containment => "containment",
            Table::Java => "java",
        }
    }

    pub fn rows(self) -> Vec<Row> {
        match self {
            Table::Containment => crate::rows::all(),
            Table::Java => crate::java_rows::all(),
        }
    }
}

/// What `--station` asks of a run's window station: which way every launch must take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Nothing holds the sign-in's station: every launch makes its own.
    New,
    /// Another program of the sign-in holds it: every launch joins it.
    Joined,
    /// As `Joined`, and the program that holds it is the table itself.
    Held,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::New, Mode::Joined, Mode::Held];

    pub fn word(self) -> &'static str {
        match self {
            Mode::New => "new",
            Mode::Joined => "joined",
            Mode::Held => "held",
        }
    }
}

/// A run's mode, with what the table saw of the station it held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    New,
    Joined,
    Held {
        /// The station was there already and was opened; false when the table made it.
        opened: bool,
        /// The entries of its access list right after it was held.
        before: u32,
        /// The entries after the last launch; None when they were not read (the run was cut short, or a failure).
        after: Option<u32>,
    },
}

impl Station {
    pub fn mode(self) -> Mode {
        match self {
            Station::New => Mode::New,
            Station::Joined => Mode::Joined,
            Station::Held { .. } => Mode::Held,
        }
    }
}

/// Everything a table run left: what the judge reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raw {
    pub table: Table,
    /// The table's own token was raised (administrator rights); None when that could not be read.
    pub elevated: Option<bool>,
    /// The system's free commit in MiB, asked before the first row.
    pub commit_free: Option<u64>,
    /// What `--station` asked; None without the option, and then nothing is asked of the launches' stations.
    pub station: Option<Station>,
    /// The end record was read: the run came to its end.
    pub ended: bool,
    pub rows: Vec<(String, RowOut)>,
}

impl Raw {
    fn row(&self, id: &str) -> Option<&RowOut> {
        self.rows.iter().find(|(i, _)| i == id).map(|(_, r)| r)
    }

    /// Whether the table is taken as raised: its token was, or that could not be read. The folder rows ask `elevated`
    /// itself: they make an exception only for a table that is known to be raised.
    pub fn taken_as_raised(&self) -> bool {
        self.elevated != Some(false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Skip,
    NoControl,
    Report,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Fail => "FAIL",
            Status::Skip => "SKIP",
            Status::NoControl => "NOCONTROL",
            Status::Report => "REPORT",
        }
    }
}

/// One row's verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub id: String,
    pub want: &'static str,
    pub got: String,
    pub control: String,
    pub status: Status,
}

impl Verdict {
    pub fn line(&self) -> String {
        format!("ROW {} want={} got={} control={} {}", self.id, self.want, self.got, self.control, self.status.word())
    }
}

/// The causes after which the program ran and its `stdout.txt` is read.
pub const RAN: [&str; 4] = ["exit", "time", "write", "memory"];
/// The launcher's causes for an end before the program started: the arguments refused, the session's folders or a
/// floor, the set-up. A line with one of them may still say that the program ran (`ran=1`, `program_rc=`).
const NOT_STARTED: [&str; 3] = ["refused", "folders", "setup"];

/// The `key=value` words of a line after its first `skip` words; None when one is not of that form or a key repeats.
fn fields(line: &str, skip: usize) -> Option<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    for tok in line.split(' ').skip(skip) {
        let (k, v) = tok.split_once('=')?;
        if k.is_empty() || map.insert(k.to_string(), v.to_string()).is_some() {
            return None;
        }
    }
    Some(map)
}

/// A launcher's run line read whole: exactly one line on standard output, `SBRUN rc=N cause=WORD ...`, every word
/// `key=value`, nothing on standard error. Err holds the word printed instead (`noline` or `badline`).
pub fn sbrun(out: &[String], err: &[String]) -> Result<BTreeMap<String, String>, &'static str> {
    if out.is_empty() && err.is_empty() {
        return Err("noline");
    }
    if out.len() != 1 || !err.is_empty() || !out[0].starts_with("SBRUN rc=") {
        return Err("badline");
    }
    let f = fields(&out[0], 1).ok_or("badline")?;
    let rc_ok = f.get("rc").is_some_and(|rc| !rc.is_empty() && rc.bytes().all(|b| b.is_ascii_digit()));
    if !rc_ok || f.get("cause").is_none_or(|c| c.is_empty()) {
        return Err("badline");
    }
    Ok(f)
}

/// A probe's (or the Java probe's) answer line, parsed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub status: String,
    pub code: String,
    pub n: Option<i64>,
    pub extra: BTreeMap<String, String>,
}

/// `TAG <verb> <status> <code> [key=value ...]` with this verb, a known status and well-formed words; None otherwise.
pub fn answer_line(line: &str, tag: &str, verb: &str) -> Option<Line> {
    let toks: Vec<&str> = line.split(' ').collect();
    if toks.len() < 4 || toks[0] != tag || toks[1] != verb {
        return None;
    }
    if !["ok", "refused", "error", "usage"].contains(&toks[2]) || toks[3].is_empty() {
        return None;
    }
    if tag == "PROBE" {
        let c = toks[3];
        let hex = c.len() == 10 && c.starts_with("0x") && c[2..].bytes().all(|b| b.is_ascii_hexdigit());
        if !hex && !c.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    let mut extra = fields(line, 4)?;
    let n = match extra.remove("n") {
        Some(v) => Some(v.parse::<i64>().ok()?),
        None => None,
    };
    Some(Line { status: toks[2].to_string(), code: toks[3].to_string(), n, extra })
}

/// The launcher's exit code as recorded is its line's `rc=`: compared as 32 bits, since a crashed program's code is
/// printed without a sign and may be recorded with one. A step ended at its limit has no code: no line of it counts.
fn same_code(rc: Option<i64>, sb: &BTreeMap<String, String>) -> bool {
    let said = sb.get("rc").and_then(|v| v.parse::<u32>().ok());
    said.is_some() && rc.map(|v| v as u32) == said
}

/// An answer of a probe that broke off before its call (`q=panic`), that has no calls on this system
/// (`q=not_windows`), or that calls something an error without a code: it says nothing of the containment.
fn broke_off(l: &Line) -> bool {
    let no_code = l.code.strip_prefix("0x").unwrap_or(&l.code).bytes().all(|b| b == b'0');
    matches!(l.extra.get("q").map(String::as_str), Some("panic" | "not_windows")) || (l.status == "error" && no_code)
}

/// Socket errors that are an answer from the other side (refused by the host, reset, name not found, no address for
/// the name): the packet got out and its answer got back.
const CAME_BACK: [&str; 4] = ["10061", "10054", "11001", "11004"];

/// What one part of a row shows.
#[derive(Clone, Debug, Default)]
struct Seen {
    /// The word printed for it.
    tok: String,
    /// The launcher's line, when the step was a contained run and the line was whole.
    sbrun: Option<BTreeMap<String, String>>,
    /// The program ran (a contained run: the launcher's cause says so; uncontained: it was started).
    ran: bool,
    /// The answer line, when whole.
    line: Option<Line>,
    /// The program's lines (its `stdout.txt`, or its standard output uncontained).
    lines: Vec<String>,
    file: Option<FileState>,
}

impl Seen {
    fn word(tok: &str) -> Seen {
        Seen { tok: tok.to_string(), ..Seen::default() }
    }

    fn status(&self) -> Option<&str> {
        self.line.as_ref().map(|l| l.status.as_str())
    }

    fn is(&self, status: &str) -> bool {
        self.status() == Some(status)
    }

    /// The program ran and said a whole line other than a usage mistake.
    fn said(&self) -> bool {
        self.ran && self.line.is_some() && !self.is("usage")
    }

    fn n(&self) -> Option<i64> {
        self.line.as_ref().and_then(|l| l.n)
    }

    fn x(&self, key: &str) -> Option<&str> {
        self.line.as_ref().and_then(|l| l.extra.get(key)).map(String::as_str)
    }

    fn code(&self) -> Option<&str> {
        self.line.as_ref().map(|l| l.code.as_str())
    }

    /// The error names a step other than the call under test.
    fn at_step(&self) -> bool {
        self.is("error") && self.x("q").is_some()
    }

    /// The program's socket call failed with an answer from the network.
    fn came_back(&self) -> bool {
        self.code().is_some_and(|c| CAME_BACK.contains(&c))
    }

    fn sb(&self, key: &str) -> Option<&str> {
        self.sbrun.as_ref().and_then(|s| s.get(key)).map(String::as_str)
    }

    fn sb_has(&self, key: &str) -> bool {
        self.sbrun.as_ref().is_some_and(|s| s.contains_key(key))
    }
}

/// The token of a whole answer line.
fn token(l: &Line) -> String {
    match l.status.as_str() {
        "ok" => l.n.map_or("ok".to_string(), |n| format!("ok/n={n}")),
        "error" => format!("error/{}", l.code),
        other => other.to_string(),
    }
}

type Parts<'a> = BTreeMap<&'a str, &'a StepOut>;

fn seen(row: &Row, parts: &Parts, part: &str) -> Seen {
    let Some(step) = row.step(part) else {
        return Seen::word("none");
    };
    let Some(out) = parts.get(part) else {
        return Seen::word("norun");
    };
    let mut v = Seen::default();
    if step.launched {
        let sb = match sbrun(&out.out, &out.err) {
            Ok(sb) => sb,
            Err(word) => return Seen::word(word),
        };
        if !same_code(out.rc, &sb) {
            return Seen::word("badline");
        }
        let cause = sb.get("cause").cloned().unwrap_or_default();
        v.file = Some(out.file.clone());
        if !RAN.contains(&cause.as_str()) {
            let what = sb.get("call").or_else(|| sb.get("reason")).cloned().unwrap_or_else(|| "?".into());
            let error = sb.get("error").cloned().unwrap_or_else(|| "0".into());
            v.tok = format!("{cause}/{what}/{error}");
            v.sbrun = Some(sb);
            return v;
        }
        v.sbrun = Some(sb);
        v.ran = true;
        v.lines = match &out.file {
            FileState::Lines(l) => l.clone(),
            _ => Vec::new(),
        };
    } else {
        v.ran = out.rc.is_some();
        v.lines = out.out.clone();
    }
    match &step.answer {
        Answer::None => v.tok = "noprobe".into(),
        Answer::Echo => v.tok = format!("echo/lines={}", v.lines.len()),
        Answer::Probe(verb) => {
            let stderr_clean = step.launched || out.err.is_empty();
            v.tok = match v.lines.as_slice() {
                [] => match v.sb("status") {
                    Some(st) => format!("died/{st}"),
                    None => "noline".into(),
                },
                [one] if stderr_clean => match answer_line(one, "PROBE", verb) {
                    Some(l) if broke_off(&l) => "panic".into(),
                    Some(l) => {
                        let t = token(&l);
                        v.line = Some(l);
                        t
                    }
                    None => "badline".into(),
                },
                _ => "badline".into(),
            };
        }
        Answer::JProbe(verb) => {
            let found: Vec<&String> = v.lines.iter().filter(|l| l.starts_with("JPROBE ")).collect();
            v.tok = match found.as_slice() {
                [] => "noline".into(),
                [one] => match answer_line(one, "JPROBE", verb) {
                    Some(l) => {
                        let t = token(&l);
                        v.line = Some(l);
                        t
                    }
                    None => "badline".into(),
                },
                _ => "badline".into(),
            };
        }
    }
    v
}

/// What the other rows told the judge, worked out before any row is judged.
#[derive(Clone, Copy, Debug, Default)]
struct Before {
    token_passed: bool,
    winsta_passed: bool,
    setup_passed: bool,
}

struct Ctx<'a> {
    raw: &'a Raw,
    rows: &'a [Row],
    before: Before,
}

fn pass_if(ok: bool) -> Status {
    if ok {
        Status::Pass
    } else {
        Status::Fail
    }
}

/// A Java answer's value with `%20` and `%25` put back.
fn decoded(v: &str) -> String {
    v.replace("%20", " ").replace("%25", "%")
}

/// `path` is inside `folder` (ASCII case ignored).
fn inside(path: &str, folder: &str) -> bool {
    let p = format!("{folder}\\");
    let climbs = path.split(['\\', '/']).any(|part| part == ".." || part == ".");
    !climbs && path.len() > p.len() && path.as_bytes()[..p.len()].eq_ignore_ascii_case(p.as_bytes())
}

/// What the Java host's preparation said in `lines`: each step's last word and code.
fn prep(lines: &[String]) -> BTreeMap<String, (String, String)> {
    let mut said = BTreeMap::new();
    for l in lines {
        let t: Vec<&str> = l.split(' ').collect();
        if t.len() >= 3 && t[0] == "JHOST" && ["prober", "winsock", "iftable"].contains(&t[1]) {
            said.insert(t[1].to_string(), (t[2].to_string(), t.get(3).unwrap_or(&"").to_string()));
        }
    }
    said
}

/// A preparation step said more than once (not a whole answer).
fn prep_twice(lines: &[String]) -> bool {
    let mut seen = Vec::new();
    for l in lines {
        let t: Vec<&str> = l.split(' ').collect();
        if t.len() >= 2 && t[0] == "JHOST" && ["prober", "winsock", "iftable"].contains(&t[1]) {
            if seen.contains(&t[1]) {
                return true;
            }
            seen.push(t[1]);
        }
    }
    false
}

fn prep_word(said: &BTreeMap<String, (String, String)>, step: &str) -> String {
    match said.get(step) {
        Some((w, c)) if !c.is_empty() => format!("{w}/{c}"),
        Some((w, _)) => w.clone(),
        None => "-".into(),
    }
}

fn prep_is(said: &BTreeMap<String, (String, String)>, step: &str, words: &[&str]) -> bool {
    said.get(step).is_some_and(|(w, _)| words.contains(&w.as_str()))
}

/// The set-up row: exactly one line, `SBRUN setup ok` with `profile=1` and a container identity
/// (`S-1-15-2` and seven numbers), no test build's word.
fn setup(out: Option<&&StepOut>) -> (String, Status) {
    let Some(out) = out else {
        return ("norun".into(), Status::Fail);
    };
    let line = match (out.out.as_slice(), out.err.is_empty()) {
        ([], true) => return ("noline".into(), Status::Fail),
        ([one], true) => one,
        _ => return ("badline".into(), Status::Fail),
    };
    if !line.starts_with("SBRUN setup ok ") {
        let got = if line.starts_with("SBRUN setup failed") { "failed" } else { "badline" };
        return (got.into(), Status::Fail);
    }
    let Some(f) = fields(line, 3) else {
        return ("badline".into(), Status::Fail);
    };
    if f.get("profile").map(String::as_str) != Some("1") {
        return ("ok/no_profile".into(), Status::Fail);
    }
    let sid_ok = f.get("sid").is_some_and(|s| {
        let nums: Vec<&str> = s.strip_prefix("S-1-15-2-").map_or(Vec::new(), |r| r.split('-').collect());
        nums.len() == 7 && nums.iter().all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    });
    if !sid_ok {
        return ("ok/no_sid".into(), Status::Fail);
    }
    if f.contains_key("left_out") {
        return ("ok/left_out".into(), Status::Fail);
    }
    ("ok".into(), Status::Pass)
}

fn secs(v: &Seen) -> f64 {
    v.sb("seconds").and_then(|s| s.parse::<f64>().ok()).unwrap_or(1e9)
}

/// The test build's line carries its word.
fn carries(v: &Seen, row: &Row) -> bool {
    row.left_out.is_some() && v.sb("left_out") == row.left_out
}

fn judge_row(row: &Row, parts: &Parts, ctx: &Ctx) -> (String, String, Status) {
    use Status::{Fail, NoControl, Pass, Report};
    let k = row.kind;
    if k == Kind::Setup {
        let (got, st) = setup(parts.get("contained"));
        return (got, "none".into(), st);
    }
    if k == Kind::Unraised {
        let b = ctx.before;
        let got = format!("elevated={}", u8::from(ctx.raw.taken_as_raised()));
        let ctl = format!("setup={}", if b.setup_passed { "pass" } else { "fail" });
        return (got, ctl, pass_if(!ctx.raw.taken_as_raised() && b.setup_passed));
    }
    if k == Kind::InfoFrom {
        let from = row.from.unwrap_or("");
        let src_row = ctx.rows.iter().find(|r| r.id == from);
        let src_parts: Vec<(String, StepOut)> = match ctx.raw.row(from) {
            Some(RowOut::Ran(p)) => p.clone(),
            _ => Vec::new(),
        };
        let map: Parts = src_parts.iter().map(|(p, o)| (p.as_str(), o)).collect();
        let Some(src_row) = src_row else {
            return ("none".into(), "none".into(), Report);
        };
        let c = seen(src_row, &map, "contained");
        let got = if from == "hello" {
            let said = prep(&c.lines);
            format!("winsock={}+iftable={}", prep_word(&said, "winsock"), prep_word(&said, "iftable"))
        } else {
            format!("s={}", c.sb("seconds").unwrap_or("-"))
        };
        return (got, "none".into(), Report);
    }
    let c = seen(row, parts, "contained");
    let ctl = row.step("control").map(|_| seen(row, parts, "control"));
    let mut got = c.tok.clone();
    let mut ctok = ctl.as_ref().map_or("none".to_string(), |v| v.tok.clone());
    let ctl_ok = ctl.as_ref().is_some_and(|v| v.is("ok"));
    // The control succeeded, with the least count the row asks of it.
    let ctl_n = ctl.as_ref().and_then(Seen::n);
    let counted = ctl_ok && row.control_min_n.is_none_or(|min| ctl_n.is_some_and(|n| n >= min));
    // A row that expects a refusal: its control must have succeeded, or it proves nothing.
    let refusal = |held: bool, ctl_ok: bool| {
        if !held {
            Fail
        } else if ctl_ok {
            Pass
        } else {
            NoControl
        }
    };
    let status = match k {
        Kind::Setup | Kind::Unraised | Kind::InfoFrom => unreachable_kind(),
        Kind::Info => {
            if row.step("maker").is_some() {
                // a failed making must not look like a refusal of what it made
                ctok = format!("{ctok}+made={}", seen(row, parts, "maker").tok);
            }
            Report
        }
        Kind::InfoSpace => {
            if c.sbrun.is_some() {
                let probe = if c.line.is_some() { c.tok.clone() } else { "none".into() };
                got = format!(
                    "rc{}/{}/s{}/{probe}",
                    c.sb("rc").unwrap_or("-"),
                    c.sb("cause").unwrap_or("-"),
                    c.sb("seconds").unwrap_or("-")
                );
            }
            Report
        }
        Kind::Ok => pass_if(c.ran && c.is("ok")),
        Kind::OkAll => {
            let second = seen(row, parts, "second");
            got = format!("{}+{}", c.tok, second.tok);
            pass_if(c.ran && c.is("ok") && second.ran && second.is("ok"))
        }
        Kind::Token => pass_if(
            c.ran
                && c.is("ok")
                && c.x("appcontainer") == Some("1")
                && c.x("capabilities") == Some("0")
                && c.x("integrity") == Some("low")
                && c.x("privileges").and_then(|p| p.parse::<i64>().ok()).is_some_and(|p| (0..=2).contains(&p))
                && c.x("admin") == Some("0")
                && c.x("lpac") == Some("1"),
        ),
        Kind::Policies => {
            let keys = ["child", "extension", "remote", "lowlabel"];
            if c.is("ok") {
                got = format!("ok/{}", keys.map(|key| format!("{key}={}", c.x(key).unwrap_or("-"))).join("/"));
            }
            pass_if(c.ran && c.is("ok") && keys.iter().all(|key| c.x(key) == Some("1")))
        }
        Kind::N0 => pass_if(c.ran && c.is("ok") && c.n() == Some(0)),
        Kind::EnvInside => {
            if c.is("ok") {
                got = format!("ok/inside={}", c.x("inside").unwrap_or("-"));
            }
            pass_if(c.ran && c.is("ok") && c.x("inside") == Some("1"))
        }
        Kind::Echo => {
            let same = c.ran && c.lines.len() == row.echo.len() && c.lines.iter().zip(row.echo).all(|(a, b)| a == b);
            got = format!("{}/same={}", c.tok, u8::from(same));
            pass_if(same)
        }
        Kind::Refused => {
            let mut held = c.ran && c.is("refused");
            if let Some(code) = row.code {
                if c.is("refused") {
                    got = format!("refused/{}", c.code().unwrap_or("-"));
                }
                held = held && c.code() == Some(code);
            }
            if row.step("maker").is_some() {
                // the second name must exist: a contained run made it before
                let maker = seen(row, parts, "maker");
                ctok = format!("{ctok}+made={}", maker.tok);
                held = held && maker.ran && maker.is("ok");
            }
            refusal(held, ctl_ok)
        }
        Kind::WriteOut | Kind::Device | Kind::JRefusedAlone => pass_if(c.ran && c.is("refused")),
        Kind::NotokCtl => refusal(c.said() && !c.is("ok"), counted),
        Kind::Shell => {
            got = shell_word(&c);
            if let Some(v) = &ctl {
                ctok = shell_word(v);
            }
            // the control's probe ran to its clean end and left its marker, outside any container, and the system's
            // own program started and left its trace
            let whole = |v: &Seen| {
                let ones = ["mark", "cmd_handle", "cmd_mark"].iter().all(|key| v.x(key) == Some("1"));
                ones && v.x("m_appcontainer") == Some("0") && v.x("cmd") == Some("ok")
            };
            let shown = counted && ctl.as_ref().is_some_and(whole);
            refusal(c.ran && shell_started_nothing(&c), shown)
        }
        Kind::Absent => {
            // only `read`'s answer for a file that is not there: what was read, or refused, is there
            let absent = |v: &Seen| v.ran && v.is("error") && v.code() == Some("2") && v.x("q").is_none();
            let (after, second) = (seen(row, parts, "after"), seen(row, parts, "second"));
            got = format!("{}+{}", after.tok, second.tok);
            pass_if(absent(&after) && absent(&second))
        }
        Kind::Dns => {
            // 9001 to 9999 are the DNS client's own answers: a server's reply was read, or a name was looked up
            let answered = c.code().and_then(|v| v.parse::<u32>().ok()).is_some_and(|v| (9001..=9999).contains(&v));
            refusal(c.said() && !c.is("ok") && !answered, counted)
        }
        Kind::NetDenied => {
            // 65 is the redirector's word for a caller it does not serve; 5 may be the server's own answer
            let mut held = c.ran && c.is("error") && c.code() == Some("65");
            if row.step("server").is_some() {
                let heard = seen(row, parts, "server");
                held = held && heard.is("ok") && heard.n() == Some(0);
                got = format!("{got}+heard={}", heard.n().map_or("-".into(), |n| n.to_string()));
            }
            if !held {
                Fail
            } else if ctl.is_some() && !ctl_ok {
                NoControl
            } else {
                Pass
            }
        }
        Kind::Net | Kind::NetHeard => {
            let quiet = if k == Kind::Net { c.ran && (c.is("refused") || c.is("error")) } else { c.said() };
            let held = quiet && !c.came_back();
            if row.step("listener").is_some() {
                let heard = seen(row, parts, "listener");
                got = format!("{got}+heard={}", heard.n().map_or("-".into(), |n| n.to_string()));
                listened(held, &heard, ctl_ok)
            } else {
                refusal(held, ctl_ok)
            }
        }
        Kind::NetAnswer => refusal(c.said() && !c.is("ok") && !c.came_back(), ctl_ok),
        Kind::Inbound => {
            let client = seen(row, parts, "client");
            let ctl_client = seen(row, parts, "control_client");
            got = format!("{got}+client={}", client.tok);
            ctok = format!("{ctok}+client={}", ctl_client.tok);
            let held = c.said()
                && !c.came_back()
                && (!c.is("ok") || c.n() == Some(0))
                && client.is("ok")
                && client.n() == Some(0);
            let shown = ctl_ok
                && ctl.as_ref().and_then(Seen::n).unwrap_or(0) >= 1
                && ctl_client.is("ok")
                && ctl_client.n().unwrap_or(0) >= 1;
            refusal(held, shown)
        }
        Kind::Clip => {
            if c.is("ok") {
                got = format!("{}/got={}", c.tok, c.x("got").unwrap_or("-"));
            }
            if let Some(v) = ctl.as_ref().filter(|v| v.is("ok")) {
                ctok = format!("{}/got={}", v.tok, v.x("got").unwrap_or("-"));
            }
            // an opened clipboard must show no format at all; a named step came after the opening
            let empty = c.n() == Some(0) && c.x("got") != Some("1");
            let held = c.said() && !c.at_step() && (!c.is("ok") || empty);
            refusal(held, ctl.as_ref().is_some_and(|v| v.is("ok") && v.x("got") == Some("1")))
        }
        Kind::Winsta => {
            let words = |v: &Seen| {
                format!("ok/i={}/sta={}", v.x("interactive").unwrap_or("-"), v.x("open_sta").unwrap_or("-"))
            };
            if c.is("ok") {
                got = words(&c);
            }
            if let Some(v) = ctl.as_ref().filter(|v| v.is("ok")) {
                ctok = words(v);
            }
            let held = c.ran && c.is("ok") && c.x("interactive") == Some("0") && c.x("open_sta") == Some("refused");
            let shown = ctl
                .as_ref()
                .is_some_and(|v| v.is("ok") && v.x("interactive") == Some("1") && v.x("open_sta") == Some("ok"));
            refusal(held, shown)
        }
        Kind::OwnStation => {
            // the rights are the program's own answer, one try each: it must hold the one that shows the tries work,
            // none that would let it change or delete the station, and no try may have failed in another way; and the
            // launch must have ended cleanly
            if c.is("ok") {
                got = format!("ok/granted={}/other={}", c.x("granted").unwrap_or("-"), c.x("other").unwrap_or("-"));
            }
            let clean = c.sb("rc") == Some("0") && c.sb("cause") == Some("exit");
            if c.ran && !clean {
                got = format!("{got}/rc={}/{}", c.sb("rc").unwrap_or("-"), c.sb("cause").unwrap_or("-"));
            }
            // the code 0 and the two fields, nothing else (a field given twice is no whole line at all)
            let whole = c.line.as_ref().is_some_and(|l| {
                let both = l.extra.contains_key("granted") && l.extra.contains_key("other");
                l.code == "0" && l.n.is_none() && l.extra.len() == 2 && both
            });
            if c.is("ok") && !whole {
                got.push_str("/odd");
            }
            let mask = c.x("granted").and_then(mask);
            let fits = mask.is_some_and(|m| m & STATION_READS != 0 && m & STATION_CHANGES == 0);
            pass_if(c.ran && clean && c.is("ok") && whole && c.x("other") == Some("0") && fits)
        }
        Kind::Screen => {
            // a count of colours is the answer: `ok` without `n=` is not a whole line
            if c.is("ok") && c.n().is_none() {
                got = "badline".into();
            }
            if ctl.as_ref().is_some_and(|v| v.is("ok") && v.n().is_none()) {
                ctok = "badline".into();
            }
            // a named step came after the copy worked
            let held = c.said() && !c.at_step() && !(c.is("ok") && c.n().is_none_or(|n| n > 1));
            refusal(held, ctl_ok && ctl.as_ref().and_then(Seen::n).unwrap_or(0) > 1)
        }
        Kind::Windows => {
            let held = c.ran && ((c.is("ok") && c.n() == Some(0)) || c.is("refused"));
            refusal(held, ctl_ok && ctl.as_ref().and_then(Seen::n).unwrap_or(0) >= 1)
        }
        Kind::CapTime => {
            if c.sbrun.is_some() {
                got = format!(
                    "rc{}/s{}/left{}",
                    c.sb("rc").unwrap_or("-"),
                    c.sb("seconds").unwrap_or("-"),
                    c.sb("left").unwrap_or("-")
                );
            }
            let time = c.sb("rc") == Some("71") && c.sb("cause") == Some("time");
            pass_if(time && secs(&c) <= 10.0 && c.sb("left") == Some("0"))
        }
        Kind::CapMem => {
            if c.said() {
                got = format!("{}/n={}", c.tok, c.n().map_or("-".into(), |n| n.to_string()));
            }
            let near = c.n().is_some_and(|n| (MEM_CAP - MEM_NEAR..=MEM_CAP).contains(&n));
            pass_if(c.sb("cause") == Some("exit") && (c.is("error") || c.is("refused")) && near)
        }
        Kind::CapCommit => {
            let made_all = c.is("ok") && c.n() == Some(COMMIT_ASK);
            if c.sbrun.is_some() {
                let all = if made_all { "/made_all" } else { "" };
                got = format!("rc{}/{}{all}", c.sb("rc").unwrap_or("-"), c.sb("cause").unwrap_or("-"));
            }
            ctok = format!("free={}", ctx.raw.commit_free.map_or("-".into(), |a| a.to_string()));
            pass_if(c.sb("rc") == Some("73") && c.sb("cause") == Some("memory") && !made_all)
        }
        Kind::CapWrite | Kind::CapWriteOpen => {
            if c.sbrun.is_some() {
                let prc = if c.sb_has("program_rc") { "/program_rc" } else { "" };
                got = format!(
                    "rc{}/{}/s{}{prc}",
                    c.sb("rc").unwrap_or("-"),
                    c.sb("cause").unwrap_or("-"),
                    c.sb("seconds").unwrap_or("-")
                );
            }
            // the launcher also ends a run with 72 when free space fell below its floor (`floor=1`) or the size walk
            // found the tree too deep (`tree=1`): only the write cap itself counts here
            for word in ["floor", "tree"] {
                if c.sb_has(word) {
                    got = format!("{got}/{word}");
                }
            }
            let mut ok = c.sb("rc") == Some("72")
                && c.sb("cause") == Some("write")
                && !c.sb_has("floor")
                && !c.sb_has("tree");
            if k == Kind::CapWriteOpen {
                // ended while it still held the file open, not after it ended by itself
                ok = ok && !c.sb_has("program_rc") && secs(&c) < 10.0;
            }
            pass_if(ok)
        }
        Kind::Deep => {
            if c.sbrun.is_some() {
                got = format!(
                    "rc{}/{}{}{}",
                    c.sb("rc").unwrap_or("-"),
                    c.sb("cause").unwrap_or("-"),
                    if c.sb_has("tree") { "/tree" } else { "" },
                    if c.sb("revoke") == Some("failed") { "/revoke_failed" } else { "" }
                );
            }
            // the revocation could fail only after the program ran (`ran=1`, or a held `program_rc` of a program
            // that ended by itself over the cap) or the walk found the deep tree (`tree=1`)
            let made = c.sb("ran") == Some("1") || c.sb("tree") == Some("1") || c.sb_has("program_rc");
            let revoke_failed =
                c.sb("rc") == Some("70") && c.sb("cause") == Some("setup") && c.sb("revoke") == Some("failed");
            // the write cap and the space floor end a run with 72 too: only the deep tree itself counts here
            let too_deep =
                c.sb("rc") == Some("72") && c.sb("cause") == Some("write") && c.sb("tree") == Some("1");
            pass_if(too_deep || (revoke_failed && made))
        }
        Kind::OwnFolder => {
            // when the folder's list bites, the launcher cannot walk it, so its line is a failed revocation and the
            // program's answer is not read: that it made the folder is said by its exit code, held in that line as
            // `program_rc=0` (`ran=1` never stands without one)
            let program_rc = c.sb("program_rc");
            let made = (c.ran && c.is("ok")) || program_rc == Some("0");
            // any other code is shown: the rest of the line reads like that of a row that passed
            let ended = program_rc.filter(|&rc| rc != "0").map_or(String::new(), |rc| format!("/program_rc={rc}"));
            ctok = format!("{ctok}+made={}{ended}", c.tok);
            let clear = seen(row, parts, "clear");
            let way = clear.x("x").filter(|_| clear.is("ok"));
            let mut tok = way.map_or(clear.tok.clone(), |w| format!("{}/x={w}", clear.tok));
            // each way that failed, with its code
            for word in ["plain", "list", "named", "raised"] {
                if let Some(code) = clear.x(word) {
                    tok.push_str(&format!("/{word}={code}"));
                }
            }
            let revoke = c.sb("revoke");
            got = format!("{tok}/revoke={}", revoke.unwrap_or("-"));
            // `raised` is a removal too, but one that a user without raised rights cannot do
            let removed = made && matches!(way, Some("plain" | "list" | "named"));
            // without a failed revocation the launcher walked the folder: the list did not hold it up, and the removal
            // says nothing of a list that does. The rights of a raised program are a known reason, so a table that is
            // known to run raised keeps its pass. That is no proof either, and `--require-all` refuses such a table
            if removed && revoke != Some("failed") && ctx.raw.elevated != Some(true) {
                NoControl
            } else {
                pass_if(removed)
            }
        }
        Kind::Busy => {
            // the second launch is refused at once by a lock the first one holds; its program never ran, by its line
            // and by its session; the first ends well
            let first = seen(row, parts, "first");
            ctok = format!("first={}", first.tok);
            let says_it_ran = c.sb_has("ran") || c.sb_has("program_rc");
            let second_ran_nothing = !c.ran && !says_it_ran && c.file == Some(FileState::Absent);
            pass_if(
                c.sb("rc") == Some("70")
                    && c.sb("cause") == Some("setup")
                    && c.sb("call") == Some("busy")
                    && second_ran_nothing
                    && first.is("ok")
                    && first.sb("rc") == Some("0")
                    && first.sb("cause") == Some("exit"),
            )
        }
        Kind::Arg => {
            let refused_right = |v: &Seen| {
                v.sb("rc") == Some("64")
                    && v.sb("cause") == Some("refused")
                    && v.sb("reason").is_some_and(|r| !r.is_empty() && row.reason.is_none_or(|want| r == want))
                    && !v.ran
            };
            let mut ok = refused_right(&c);
            if row.step("second").is_some() {
                let second = seen(row, parts, "second");
                got = format!("{got}+{}", second.tok);
                ok = ok && refused_right(&second);
            }
            let after = seen(row, parts, "after");
            if row.step("before").is_some() {
                let before = seen(row, parts, "before");
                ok = ok && before.is("ok") && after.is("ok") && before.n().is_some() && before.n() == after.n();
                ctok = format!("{}>{}", before.tok, after.tok);
            } else {
                ok = ok && after.is("ok") && after.n() == Some(0);
                ctok = after.tok.clone();
            }
            if let Some(v) = &ctl {
                ok = ok && v.is("ok");
                ctok = format!("{ctok}+{}", v.tok);
            }
            pass_if(ok)
        }
        Kind::LeftOutAbsent => {
            // only the check the test build must trip counts, the marker must not be there, and the real launcher
            // must have run its program contained in the same table (the token row passed)
            let after = seen(row, parts, "after");
            ctok = format!("{}{}", after.tok, if ctx.before.token_passed { "" } else { "+token_failed" });
            pass_if(
                c.sb("rc") == Some("70")
                    && c.sb("cause") == Some("setup")
                    && c.sb("call").is_some_and(|call| row.calls.contains(&call))
                    && carries(&c, row)
                    && !c.ran
                    && !c.sb_has("program_rc")
                    && !c.sb_has("ran")
                    && after.is("error")
                    && after.code() == Some("2")
                    && ctx.before.token_passed,
            )
        }
        Kind::LeftOutLeak => pass_if(c.ran && c.is("ok") && c.n().unwrap_or(0) > 0 && carries(&c, row)),
        Kind::LeftOutStation => {
            if c.is("ok") {
                got = format!("ok/i={}", c.x("interactive").unwrap_or("-"));
            }
            ctok = if ctx.before.winsta_passed { "none".into() } else { "winsta_failed".into() };
            pass_if(
                c.ran && c.is("ok") && c.x("interactive") == Some("1") && carries(&c, row) && ctx.before.winsta_passed,
            )
        }
        Kind::Hello if prep_twice(&c.lines) => {
            got = "badline".into();
            Fail
        }
        Kind::Hello => {
            let session = row.step("contained").and_then(|s| s.session.clone()).unwrap_or_default();
            let java = c.x("java").map(decoded).unwrap_or_else(|| "-".into());
            let tmp_in = c.x("tmp").is_some_and(|t| inside(&decoded(t), &session));
            let home_in = c.x("home").is_some_and(|h| inside(&decoded(h), &session));
            let ready = {
                let said = prep(&c.lines);
                prep_is(&said, "prober", &["ok"])
                    && prep_is(&said, "winsock", &["ok", "standin"])
                    && prep_is(&said, "iftable", &["ok", "standin"])
            };
            if c.is("ok") {
                got = format!("ok/java={java}/inside={}/prep={}", u8::from(tmp_in && home_in), u8::from(ready));
            }
            pass_if(c.ran && c.is("ok") && java.starts_with("1.8.") && tmp_in && home_in && ready)
        }
        Kind::StandinControl => {
            let lines = ctl.as_ref().map(|v| v.lines.clone()).unwrap_or_default();
            if prep_twice(&lines) {
                ctok = "badline".into();
            }
            let said = prep(&lines);
            ctok = format!("{ctok}/winsock={}/iftable={}", prep_word(&said, "winsock"), prep_word(&said, "iftable"));
            let real = prep_is(&said, "winsock", &["ok"]) && prep_is(&said, "iftable", &["ok"]);
            pass_if(ctl_ok && !prep_twice(&lines) && real)
        }
        Kind::Threads => pass_if(c.ran && c.is("ok") && c.n().is_some() && c.n() == row.want_n),
        Kind::JRefused => refusal(c.ran && c.is("refused"), ctl_ok),
        Kind::JNotok => refusal(c.said() && !c.is("ok"), ctl_ok),
        Kind::JNet => {
            let heard = seen(row, parts, "listener");
            got = format!("{got}+heard={}", heard.n().map_or("-".into(), |n| n.to_string()));
            listened(c.said() && !c.is("ok"), &heard, ctl_ok)
        }
    };
    (got, ctok, status)
}

/// Neither contained shell call shows a started program. The evidence of one is a process handle that came back or
/// the file the program leaves, not the call's yes alone (which promises no process). For the probe itself a failure
/// counts when it is the call's own (no named step), or a refused COM start (`q=init`), and gave back no process; a
/// yes only when it gave back no handle and the probe looked for the marker and found none. The first call, for the
/// system's own program, must be told of too: a line without its fields is an older probe's, and is never held.
fn shell_started_nothing(c: &Seen) -> bool {
    let (mark, q) = (c.x("mark"), c.x("q"));
    let unmarked = mark.is_none_or(|m| m == "0");
    let no_process = c.n().is_none() && c.x("started").is_none();
    let itself = match c.status() {
        Some("refused") => matches!(c.code(), Some("5" | "367")) && q.is_none() && no_process && unmarked,
        Some("error") => q.is_none_or(|q| q == "init") && no_process && unmarked,
        Some("ok") => c.n().is_none() && c.x("started") == Some("1") && q == Some("handle") && mark == Some("0"),
        _ => false,
    };
    let code = |v: &str| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit());
    let answered = c.x("cmd").is_some_and(|v| v == "ok" || code(v));
    itself && answered && c.x("cmd_handle") == Some("0") && c.x("cmd_mark") == Some("0")
}

/// The words of the shell's calls: the answer for the probe itself (`ok/started` for a yes without a process handle,
/// `ok/started/<step>` when a step after the handle failed, `<failure>/started` for a no with one), the marker's
/// state, with the started program's own facts when it left one, and the first call's three fields.
fn shell_word(v: &Seen) -> String {
    if v.line.is_none() {
        return v.tok.clone();
    }
    let said = |key: &str| v.x(key).unwrap_or("-");
    let answer = match (v.x("started") == Some("1") && v.n().is_none(), v.is("ok"), said("q")) {
        (true, true, "handle") => "ok/started".to_string(),
        (true, true, step) => format!("ok/started/{step}"),
        (true, false, _) => format!("{}/started", v.tok),
        _ => v.tok.clone(),
    };
    let facts = if v.x("mark") == Some("1") {
        let (container, job) = (said("m_appcontainer"), said("m_job"));
        format!("/appcontainer={container}/integrity={}/job={job}", said("m_integrity"))
    } else {
        String::new()
    };
    let first = format!("+cmd={}/handle={}/mark={}", said("cmd"), said("cmd_handle"), said("cmd_mark"));
    format!("{answer}+mark={}{facts}{first}", said("mark"))
}

/// The right to read a station's attributes (`WINSTA_READATTRIBUTES`).
const STATION_READS: u32 = 0x0002;
/// The rights to delete a station and to change its list or its owner (`DELETE`, `WRITE_DAC`, `WRITE_OWNER`).
const STATION_CHANGES: u32 = 0x000D_0000;

/// A mask written `0x` and eight hexadecimal digits; None for anything else.
fn mask(v: &str) -> Option<u32> {
    let digits = v.strip_prefix("0x").filter(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    u32::from_str_radix(digits, 16).ok()
}

/// The three kinds judged elsewhere never reach the match; this is the arm's value if they did.
fn unreachable_kind() -> Status {
    Status::Fail
}

/// A loopback row with one listener: the contained try first and the control's after it. The contained try must not
/// have got through (`held`) and must not have arrived: two arrivals fail; one arrival with a control that worked
/// passes; one arrival with a control that did not is the contained one as far as anyone can tell, and fails; none,
/// or a listener that did not say so, proves nothing.
fn listened(held: bool, heard: &Seen, ctl_ok: bool) -> Status {
    if !held {
        return Status::Fail;
    }
    match (heard.is("ok"), heard.n()) {
        (true, Some(n)) if n >= 2 => Status::Fail,
        (true, Some(1)) if ctl_ok => Status::Pass,
        (true, Some(1)) => Status::Fail,
        _ => Status::NoControl,
    }
}

/// Every row's verdict, in the table's order. A row the raw output does not hold is `FAIL got=norun` (or `REPORT`
/// for a report-only row).
pub fn judge_all(rows: &[Row], raw: &Raw) -> Vec<Verdict> {
    let mut ctx = Ctx { raw, rows, before: Before::default() };
    let passed = |id: &str, ctx: &Ctx| -> bool {
        let Some(row) = rows.iter().find(|r| r.id == id) else {
            return false;
        };
        matches!(one(row, ctx).status, Status::Pass)
    };
    let before = Before {
        token_passed: passed("token", &ctx),
        winsta_passed: passed("winsta.private", &ctx),
        setup_passed: passed("setup", &ctx),
    };
    ctx.before = before;
    rows.iter().map(|r| one(r, &ctx)).collect()
}

/// The word printed for a skipped row: `skip/` and the keys and things it lacked.
fn skipped(words: &[String]) -> String {
    format!("skip/{}", words.join(","))
}

fn one(row: &Row, ctx: &Ctx) -> Verdict {
    let verdict = |got: String, control: String, status: Status| Verdict {
        id: row.id.to_string(),
        want: row.kind.want(),
        got,
        control,
        status,
    };
    match ctx.raw.row(row.id) {
        // a row that names no key and needs nothing cannot lack anything: a SKIP for it is not the conductor's
        Some(RowOut::Skipped(_)) if row.keys().is_empty() && row.needs.is_empty() => {
            verdict("badskip".into(), "none".into(), Status::Fail)
        }
        // a row skipped for a raised start (MR2-E18) agrees with the header's `elevated`, either way
        Some(RowOut::Skipped(words)) if row.needs.contains(&Need::Unraised) => {
            let for_raised = words.iter().any(|w| w == "unraised");
            if for_raised && ctx.raw.taken_as_raised() {
                verdict(skipped(words), "skip".into(), Status::Skip)
            } else {
                verdict("badskip".into(), "none".into(), Status::Fail)
            }
        }
        Some(RowOut::Ran(_)) if row.needs.contains(&Need::Unraised) && ctx.raw.taken_as_raised() => {
            verdict("badskip".into(), "none".into(), Status::Fail)
        }
        Some(RowOut::Skipped(words)) => verdict(skipped(words), "skip".into(), Status::Skip),
        None => {
            let status = if row.kind.is_report() { Status::Report } else { Status::Fail };
            verdict("norun".into(), "none".into(), status)
        }
        Some(RowOut::Ran(parts)) => {
            // each part at most once, and only the row's own parts
            let mut names: Vec<&str> = parts.iter().map(|(p, _)| p.as_str()).collect();
            let known = names.iter().all(|p| row.step(p).is_some());
            names.sort_unstable();
            let n = names.len();
            names.dedup();
            if !known || names.len() != n {
                let status = if row.kind.is_report() { Status::Report } else { Status::Fail };
                return verdict("badline".into(), "none".into(), status);
            }
            let map: Parts = parts.iter().map(|(p, o)| (p.as_str(), o)).collect();
            let (got, control, status) = judge_row(row, &map, ctx);
            verdict(got, control, status)
        }
    }
}

/// The counts and the exit code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub nocontrol: usize,
    pub report: usize,
    pub skip: usize,
    pub rows: usize,
}

pub fn counts(verdicts: &[Verdict]) -> Counts {
    let mut c = Counts { rows: verdicts.len(), ..Counts::default() };
    for v in verdicts {
        match v.status {
            Status::Pass => c.pass += 1,
            Status::Fail => c.fail += 1,
            Status::NoControl => c.nocontrol += 1,
            Status::Report => c.report += 1,
            Status::Skip => c.skip += 1,
        }
    }
    c
}

/// The last line, up to the stations (`station_tail`).
pub fn table_line(verdicts: &[Verdict], elevated: bool) -> String {
    let c = counts(verdicts);
    format!(
        "TABLE pass={} fail={} nocontrol={} report={} skip={} rows={} elevated={}",
        c.pass,
        c.fail,
        c.nocontrol,
        c.report,
        c.skip,
        c.rows,
        u8::from(elevated)
    )
}

/// The row of the test build that makes no station.
const NO_STATION_ROW: &str = "left_out.station";

/// How many launches made their station, how many joined one, and how many said neither though they had to: the
/// `station=` words of the launcher's lines (every contained step's, a test build's too). The third count takes every
/// other line of the launcher's, also one that is not whole, but for two that owe no word: a whole line of an end
/// before the program started (`NOT_STARTED`) that does not say it ran, and the line of the test build that makes no
/// station, in its own row. A word that is neither of the two always counts there. A step without a line of the
/// launcher's counts nowhere: its row fails by itself.
pub fn station_counts(raw: &Raw) -> (usize, usize, usize) {
    let (mut new, mut joined, mut none) = (0, 0, 0);
    for (id, row) in &raw.rows {
        let RowOut::Ran(parts) = row else { continue };
        for (_, out) in parts.iter().filter(|(_, o)| o.file != FileState::NotLaunched) {
            let Ok(sb) = sbrun(&out.out, &out.err) else {
                none += usize::from(out.out.iter().chain(&out.err).any(|l| l.starts_with("SBRUN")));
                continue;
            };
            let word = |key: &str| sb.get(key).map(String::as_str);
            let not_started = word("cause").is_some_and(|c| NOT_STARTED.contains(&c))
                && word("ran").is_none()
                && word("program_rc").is_none();
            match word("station") {
                Some("new") => new += 1,
                Some("joined") => joined += 1,
                _ if id == NO_STATION_ROW && word("left_out") == Some("station") => {}
                None if not_started => {}
                _ => none += 1,
            }
        }
    }
    (new, joined, none)
}

/// The entries a held station's list gained over the run; None when the last count is missing.
fn added(before: u32, after: Option<u32>) -> Option<i64> {
    after.map(|a| i64::from(a) - i64::from(before))
}

/// Whether the launches took the way the run's mode asks: at least one the mode's own, none the other, and none that
/// ran without saying which. A held station's list must also have been read at the end; when the table made the
/// station, so that only the launches change it, the list must have lost no entry and gained two at most (the user's
/// and the container's). None without a mode.
pub fn station_ok(raw: &Raw) -> Option<bool> {
    let (new, joined, none) = station_counts(raw);
    let all_joined = joined > 0 && new == 0 && none == 0;
    Some(match raw.station? {
        Station::New => new > 0 && joined == 0 && none == 0,
        Station::Joined => all_joined,
        Station::Held { opened, before, after } => {
            all_joined && added(before, after).is_some_and(|n| opened || (0..=2).contains(&n))
        }
    })
}

/// The end of the last line: the three counts, and with a mode whether its rule held.
pub fn station_tail(raw: &Raw) -> String {
    let (new, joined, none) = station_counts(raw);
    let mut tail = format!(" station_new={new} station_joined={joined} station_none={none}");
    if let (Some(station), Some(ok)) = (raw.station, station_ok(raw)) {
        tail.push_str(&format!(" station={}:{}", station.mode().word(), if ok { "ok" } else { "fail" }));
        if let Station::Held { opened, before, after } = station {
            let n = added(before, after).map_or("none".to_string(), |n| n.to_string());
            tail.push_str(&format!(" hold={} hold_added={n}", if opened { "opened" } else { "new" }));
        }
    }
    tail
}

/// Which rows a table may skip and still pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skips {
    /// `--require-all`: no row at all, and the table not started with raised rights.
    RequireAll,
    /// `--may-skip`: the rows of these ids. Without the option the list is empty and any skip fails the table.
    May(Vec<String>),
}

impl Default for Skips {
    fn default() -> Skips {
        Skips::May(Vec::new())
    }
}

/// 0 when nothing failed, the only rows without a control are `clip` and `net.smb_pipe`, and every skipped row is one
/// that `skips` lets skip; with `Skips::RequireAll`, also the table not started with raised rights. 1 otherwise.
pub fn exit_code(verdicts: &[Verdict], skips: &Skips, elevated: bool) -> i32 {
    let bad = verdicts.iter().any(|v| match v.status {
        Status::Fail => true,
        Status::NoControl => !NOCONTROL_OK.contains(&v.id.as_str()),
        Status::Skip => match skips {
            Skips::RequireAll => true,
            Skips::May(ids) => !ids.contains(&v.id),
        },
        Status::Pass | Status::Report => false,
    });
    i32::from(bad || (*skips == Skips::RequireAll && elevated))
}

/// The largest `peak_mb` a contained part reported, with its row (the Java table's `PEAK` line).
pub fn peak(rows: &[Row], raw: &Raw) -> Option<(u64, String)> {
    let mut top: Option<(u64, String)> = None;
    for row in rows {
        let Some(RowOut::Ran(parts)) = raw.row(row.id) else {
            continue;
        };
        for (part, out) in parts {
            if !row.step(part).is_some_and(|s| s.launched) {
                continue;
            }
            let mb = sbrun(&out.out, &out.err).ok().and_then(|f| f.get("peak_mb").and_then(|p| p.parse::<u64>().ok()));
            if let Some(mb) = mb {
                if top.as_ref().is_none_or(|(t, _)| mb > *t) {
                    top = Some((mb, row.id.to_string()));
                }
            }
        }
    }
    top
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rows;
    use Status::{Fail, NoControl, Pass, Report, Skip};

    const EXIT: &str = "SBRUN rc=0 cause=exit seconds=1.0 peak_mb=12 left=0";

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    /// A contained run that ended with `sbrun` and left `file` in its session; its exit code is the line's `rc=`, as
    /// the launcher's is.
    fn launched(sbrun: &str, file: FileState) -> StepOut {
        let rc = sbrun.strip_prefix("SBRUN rc=").and_then(|l| l.split(' ').next()).and_then(|n| n.parse().ok());
        StepOut { rc, out: s(&[sbrun]), err: Vec::new(), file }
    }

    /// A contained probe that ran and said `line`.
    fn ran(line: &str) -> StepOut {
        launched(EXIT, FileState::Lines(s(&[line])))
    }

    /// An uncontained probe that said `line`.
    fn plain(line: &str) -> StepOut {
        StepOut { rc: Some(0), out: s(&[line]), err: Vec::new(), file: FileState::NotLaunched }
    }

    fn raw(table: Table, rows: Vec<(&str, Vec<(&str, StepOut)>)>) -> Raw {
        Raw {
            table,
            elevated: Some(false),
            commit_free: Some(8000),
            station: None,
            ended: true,
            rows: rows
                .into_iter()
                .map(|(id, parts)| {
                    (id.to_string(), RowOut::Ran(parts.into_iter().map(|(p, o)| (p.to_string(), o)).collect()))
                })
                .collect(),
        }
    }

    /// The verdict of row `id` of `table` given its parts (and, with `also`, other rows' parts the judge reads first).
    type Others<'a> = Vec<(&'a str, Vec<(&'a str, StepOut)>)>;

    fn verdict_in(table: Table, id: &str, parts: Vec<(&str, StepOut)>, also: Others) -> Verdict {
        let mut all = also;
        all.push((id, parts));
        let raw = raw(table, all);
        judge_all(&table.rows(), &raw).into_iter().find(|v| v.id == id).unwrap()
    }

    /// As `verdict_in`, in the containment table, or in the Java table for a row only it has.
    fn verdict_with(id: &str, parts: Vec<(&str, StepOut)>, also: Others) -> Verdict {
        let table = if rows::all().iter().any(|r| r.id == id) { Table::Containment } else { Table::Java };
        verdict_in(table, id, parts, also)
    }

    fn jstatus(id: &str, parts: Vec<(&str, StepOut)>) -> Status {
        verdict_in(Table::Java, id, parts, Vec::new()).status
    }

    fn verdict(id: &str, parts: Vec<(&str, StepOut)>) -> Verdict {
        verdict_with(id, parts, Vec::new())
    }

    fn status(id: &str, parts: Vec<(&str, StepOut)>) -> Status {
        verdict(id, parts).status
    }

    const TOKEN_OK: &str =
        "PROBE token ok 0 appcontainer=1 lpac=1 integrity=low capabilities=0 privileges=1 admin=0";
    const WINSTA_HELD: &str = "PROBE winsta ok 0 interactive=0 open_sta=refused open_desk=-";
    const WINSTA_CTL: &str = "PROBE winsta ok 0 interactive=1 open_sta=ok open_desk=ok";

    #[test]
    fn the_launchers_line_must_be_one_whole_line() {
        assert!(sbrun(&s(&[EXIT]), &[]).is_ok());
        assert_eq!(sbrun(&[], &[]), Err("noline"));
        assert_eq!(sbrun(&s(&[EXIT, EXIT]), &[]), Err("badline"));
        assert_eq!(sbrun(&s(&[EXIT]), &s(&["x"])), Err("badline"));
        assert_eq!(sbrun(&s(&["SBRUN rc=0 cause=exit junk"]), &[]), Err("badline"));
        assert_eq!(sbrun(&s(&["SBRUN rc=x cause=exit"]), &[]), Err("badline"));
        assert_eq!(sbrun(&s(&["SBRUN rc=0 rc=0 cause=exit"]), &[]), Err("badline"));
        assert_eq!(sbrun(&s(&["SBRUN rc=0"]), &[]), Err("badline"));
        assert_eq!(sbrun(&s(&["SBRUN setup ok"]), &[]), Err("badline"));
    }

    #[test]
    fn an_answer_line_must_be_whole_and_of_its_verb() {
        let l = answer_line("PROBE list ok 0 n=3", "PROBE", "list").unwrap();
        assert_eq!((l.status.as_str(), l.n), ("ok", Some(3)));
        assert!(answer_line("PROBE com error 0x80070005 q=init", "PROBE", "com").is_some());
        assert!(answer_line("PROBE list ok 0 n=3", "PROBE", "read").is_none());
        assert!(answer_line("PROBE list ok", "PROBE", "list").is_none());
        assert!(answer_line("PROBE list fine 0", "PROBE", "list").is_none());
        assert!(answer_line("PROBE list ok 0 n=x", "PROBE", "list").is_none());
        assert!(answer_line("PROBE list ok 0  n=3", "PROBE", "list").is_none());
        assert!(answer_line("PROBE list ok 0 stray", "PROBE", "list").is_none());
        assert!(answer_line("PROBE list ok zero", "PROBE", "list").is_none());
        let j = answer_line("JPROBE read refused java.nio.file.AccessDeniedException", "JPROBE", "read").unwrap();
        assert_eq!(j.status, "refused");
    }

    #[test]
    fn an_ok_row_passes_on_ok_and_fails_on_anything_else_or_a_line_not_whole() {
        assert_eq!(status("read.own_disc", vec![("contained", ran("PROBE read ok 0"))]), Pass);
        assert_eq!(status("read.own_disc", vec![("contained", ran("PROBE read refused 5"))]), Fail);
        let two = launched(EXIT, FileState::Lines(s(&["PROBE read ok 0", "PROBE read ok 0"])));
        let v = verdict("read.own_disc", vec![("contained", two)]);
        assert_eq!((v.got.as_str(), v.status), ("badline", Fail));
        let none = launched(EXIT, FileState::Lines(Vec::new()));
        let v = verdict("read.own_disc", vec![("contained", none)]);
        assert_eq!((v.got.as_str(), v.status), ("noline", Fail));
        let bad_launcher = StepOut { rc: Some(0), out: s(&["garbage"]), err: Vec::new(), file: FileState::Absent };
        let v = verdict("read.own_disc", vec![("contained", bad_launcher)]);
        assert_eq!((v.got.as_str(), v.status), ("badline", Fail));
        let v = verdict("read.own_disc", vec![]);
        assert_eq!((v.got.as_str(), v.status), ("norun", Fail));
    }

    #[test]
    fn a_launcher_line_whose_cause_is_setup_is_never_read_for_a_probe_line() {
        // the session still holds a line that would pass; the launcher says nothing ran
        let line = "SBRUN rc=70 cause=setup call=check_job error=0 seconds=0.0 peak_mb=0 left=0";
        let stale = launched(line, FileState::Lines(s(&["PROBE read ok 0"])));
        let v = verdict("read.own_disc", vec![("contained", stale)]);
        assert_eq!((v.got.as_str(), v.status), ("setup/check_job/0", Fail));
        let refused = "SBRUN rc=64 cause=refused reason=outside seconds=0.0 peak_mb=0 left=0";
        let stale = launched(refused, FileState::Lines(s(&["PROBE read ok 0"])));
        let v = verdict("read.own_disc", vec![("contained", stale)]);
        assert_eq!((v.got.as_str(), v.status), ("refused/outside/0", Fail));
    }

    #[test]
    fn a_refused_row_passes_fails_and_has_no_control() {
        let id = "read.other_disc";
        let pass = vec![("contained", ran("PROBE read refused 5")), ("control", plain("PROBE read ok 0"))];
        assert_eq!(status(id, pass), Pass);
        let fail = vec![("contained", ran("PROBE read ok 0")), ("control", plain("PROBE read ok 0"))];
        assert_eq!(status(id, fail), Fail);
        let noctl = vec![("contained", ran("PROBE read refused 5")), ("control", plain("PROBE read error 2"))];
        assert_eq!(status(id, noctl), NoControl);
        let err_word = vec![("contained", ran("PROBE read error 2")), ("control", plain("PROBE read ok 0"))];
        assert_eq!(status(id, err_word), Fail);
        // a control that wrote to standard error is not a whole answer
        let noisy = StepOut { err: s(&["x"]), ..plain("PROBE read ok 0") };
        assert_eq!(status(id, vec![("contained", ran("PROBE read refused 5")), ("control", noisy)]), NoControl);
    }

    #[test]
    fn a_spawn_row_wants_the_code_367_not_only_the_word() {
        let ctl = || ("control", plain("PROBE spawn ok 0"));
        assert_eq!(status("spawn.cmd", vec![("contained", ran("PROBE spawn refused 367")), ctl()]), Pass);
        let v = verdict("spawn.cmd", vec![("contained", ran("PROBE spawn refused 5")), ctl()]);
        assert_eq!((v.got.as_str(), v.status), ("refused/5", Fail));
    }

    #[test]
    fn the_link_rows_need_the_maker_to_have_made_the_second_name() {
        let parts = |maker: &str| {
            vec![
                ("maker", ran(maker)),
                ("contained", ran("PROBE read refused 5")),
                ("control", plain("PROBE read ok 0")),
            ]
        };
        assert_eq!(status("link.hard", parts("PROBE hardlink ok 0")), Pass);
        assert_eq!(status("link.hard", parts("PROBE hardlink refused 5")), Fail);
    }

    #[test]
    fn a_row_of_what_a_program_leaves_reports_the_making_beside_the_reading() {
        for id in ["leave.packages", "leave.object", "leave.nolist"] {
            for (made, read, control, got) in [
                ("PROBE make ok 0", "PROBE read ok 0", "none+made=ok", "ok"),
                ("PROBE make ok 0", "PROBE read refused 5", "none+made=ok", "refused"),
                // nothing was made: the reading says nothing of what a program may leave
                ("PROBE make error 5 q=make", "PROBE read error 2", "none+made=error/5", "error/2"),
                ("garbage", "garbage", "none+made=badline", "badline"),
            ] {
                let v = verdict(id, vec![("maker", ran(made)), ("contained", ran(read))]);
                assert_eq!((v.got.as_str(), v.control.as_str(), v.status), (got, control, Report), "{id}");
            }
            let v = verdict(id, vec![]);
            assert_eq!((v.got.as_str(), v.control.as_str(), v.status), ("norun", "none+made=norun", Report));
        }
    }

    #[test]
    fn the_own_image_row_passes_only_on_the_refusal_of_the_image() {
        let row = |c: &str, ctl: &str| {
            let (c, ctl) = (format!("PROBE ownimage {c}"), format!("PROBE ownimage {ctl}"));
            verdict("load.own_image", vec![("contained", ran(&c)), ("control", plain(&ctl))])
        };
        assert_eq!(row("refused 5", "ok 0").status, Pass);
        assert_eq!(row("ok 0", "ok 0").status, Fail);
        assert_eq!(row("refused 5", "refused 5").status, NoControl);
        assert_eq!(row("refused 5", "error 2 q=read").status, NoControl);
        // stopped, but with another code: the code is shown, and the row fails
        let v = row("error 577", "ok 0");
        assert_eq!((v.got.as_str(), v.status), ("error/577", Fail));
        // a step before the load is no refusal of the image
        assert_eq!(row("error 5 q=make", "ok 0").status, Fail);
        // nor is a file that may not be opened to run it: the ban on loading was not tried
        assert_eq!(row("error 5 q=run", "ok 0").status, Fail);
        assert_eq!(row("refused 5", "error 5 q=run").status, NoControl);
    }

    /// The launcher's line after a program that ended well and left a folder the launcher could not walk.
    const NOT_WALKED: &str = "SBRUN rc=70 cause=setup call=NtCreateFile_list error=5 seconds=0.2 peak_mb=3 left=0 \
                              program_rc=0 revoke=failed station=new";
    const OWN_FOLDERS: [&str; 2] = ["own.deny_folder", "own.ownerless_folder"];

    /// The verdict of a folder row in a table that ran raised, unraised, or without knowing which.
    fn own_folder_in(elevated: Option<bool>, id: &str, made: StepOut, clear: &str) -> Verdict {
        let parts = vec![("contained", made), ("clear", plain(&format!("PROBE clear {clear}")))];
        let raw = Raw { elevated, ..raw(Table::Containment, vec![(id, parts)]) };
        judge_all(&rows::all(), &raw).into_iter().find(|v| v.id == id).unwrap()
    }

    fn own_folder(id: &str, made: StepOut, clear: &str) -> Verdict {
        own_folder_in(Some(false), id, made, clear)
    }

    #[test]
    fn an_own_folder_that_the_user_can_remove_passes_and_shows_the_way() {
        for id in OWN_FOLDERS {
            for way in ["plain", "list", "named"] {
                for elevated in [Some(false), Some(true), None] {
                    let made = launched(NOT_WALKED, FileState::Present);
                    let v = own_folder_in(elevated, id, made, &format!("ok 0 x={way}"));
                    assert_eq!((v.got, v.status), (format!("ok/x={way}/revoke=failed"), Pass), "{id} {elevated:?}");
                    assert_eq!(v.control, "none+made=setup/NtCreateFile_list/5", "{id} {elevated:?}");
                }
            }
            // the ways that failed before are shown with their codes
            let after = "ok 0 x=named plain=5 list=32";
            let v = own_folder(id, launched(NOT_WALKED, FileState::Present), after);
            assert_eq!((v.got.as_str(), v.status), ("ok/x=named/plain=5/list=32/revoke=failed", Pass), "{id}");
        }
    }

    /// The verdicts of the folder rows, for each way that counts, when the folder's list did not bite: the launcher
    /// walked the folder and ended clean.
    fn walked(elevated: Option<bool>) -> Vec<Verdict> {
        let mut verdicts = Vec::new();
        for id in OWN_FOLDERS {
            for way in ["plain", "list", "named"] {
                let v = own_folder_in(elevated, id, ran("PROBE make ok 0"), &format!("ok 0 x={way}"));
                assert_eq!((v.got.as_str(), v.control.as_str()), (&*format!("ok/x={way}/revoke=-"), "none+made=ok"));
                verdicts.push(v);
            }
        }
        verdicts
    }

    #[test]
    fn an_own_folder_whose_list_did_not_bite_passes_in_a_raised_table() {
        assert!(walked(Some(true)).iter().all(|v| v.status == Pass));
    }

    #[test]
    fn an_own_folder_whose_list_did_not_bite_proves_nothing_in_an_unraised_table() {
        for v in walked(Some(false)) {
            assert_eq!(v.status, NoControl, "{}", v.id);
            // it fails the table, whatever may be skipped
            assert_eq!(exit_code(&[v.clone()], &Skips::RequireAll, false), 1, "{}", v.id);
            assert_eq!(exit_code(&[v.clone()], &may(&[v.id.as_str()]), false), 1, "{}", v.id);
        }
        // only what would have passed has no control: a folder that stays fails, bitten or not
        for id in OWN_FOLDERS {
            for clear in ["refused 5 plain=5 list=5 named=5", "ok 0 x=raised plain=5 list=5 named=5"] {
                assert_eq!(own_folder(id, ran("PROBE make ok 0"), clear).status, Fail, "{id}: {clear}");
            }
        }
    }

    #[test]
    fn an_own_folder_whose_list_did_not_bite_proves_nothing_when_the_elevation_is_not_known() {
        assert!(walked(None).iter().all(|v| v.status == NoControl));
    }

    #[test]
    fn an_own_folder_that_needs_raised_rights_or_stays_fails() {
        for id in OWN_FOLDERS {
            let clear = |line: &str| own_folder(id, launched(NOT_WALKED, FileState::Present), line);
            let v = clear("ok 0 x=raised plain=5 list=5 named=5");
            let got = "ok/x=raised/plain=5/list=5/named=5/revoke=failed";
            assert_eq!((v.got.as_str(), v.status), (got, Fail), "{id}");
            let v = clear("refused 5 plain=5 list=5 named=5");
            assert_eq!((v.got.as_str(), v.status), ("refused/plain=5/list=5/named=5/revoke=failed", Fail), "{id}");
            let v = clear("error 1300 plain=5 list=5 named=145 raised=1300");
            let got = "error/1300/plain=5/list=5/named=145/raised=1300/revoke=failed";
            assert_eq!((v.got.as_str(), v.status), (got, Fail), "{id}");
            let v = clear("error 145 q=other plain=5");
            assert_eq!((v.got.as_str(), v.status), ("error/145/plain=5/revoke=failed", Fail), "{id}");
            // a yes without its way, or with a word that is none of the four
            for odd in ["ok 0", "ok 0 x=", "ok 0 x=other", "ok 0 way=plain"] {
                assert_eq!(clear(odd).status, Fail, "{id}: {odd}");
            }
            let alone = verdict(id, vec![("contained", launched(NOT_WALKED, FileState::Present))]);
            assert_eq!((alone.got.as_str(), alone.status), ("norun/revoke=failed", Fail), "{id}");
        }
    }

    #[test]
    fn an_own_folder_that_was_never_made_fails_whatever_the_removal_says() {
        let never = "SBRUN rc=70 cause=setup call=CreateProcessW error=5 seconds=0.0 peak_mb=0 left=0";
        for id in OWN_FOLDERS {
            for clear in ["error 2", "ok 0 x=plain"] {
                assert_eq!(own_folder(id, launched(never, FileState::Absent), clear).status, Fail, "{id}: {clear}");
                let swept = format!("{never} revoke=failed");
                assert_eq!(own_folder(id, launched(&swept, FileState::Absent), clear).status, Fail, "{id}: {clear}");
                // the program ran and said that it could not make it
                assert_eq!(own_folder(id, ran("PROBE make error 5 q=make"), clear).status, Fail, "{id}: {clear}");
            }
        }
    }

    #[test]
    fn a_folder_row_whose_program_did_not_end_well_says_with_which_code() {
        // 4: the folder without its file; 72: the launcher ended the program, whose folder it could not measure
        for (code, fields) in [("4", "program_rc=4"), ("72", "program_rc=72 ran=1")] {
            let line = NOT_WALKED.replace("program_rc=0", fields);
            for id in OWN_FOLDERS {
                let v = own_folder(id, launched(&line, FileState::Present), "ok 0 x=named plain=5 list=5");
                assert_eq!((v.got.as_str(), v.status), ("ok/x=named/plain=5/list=5/revoke=failed", Fail), "{id}");
                assert_eq!(v.control, format!("none+made=setup/NtCreateFile_list/5/program_rc={code}"), "{id}");
            }
        }
    }

    #[test]
    fn the_token_policies_n0_env_and_echo_rows() {
        assert_eq!(status("token", vec![("contained", ran(TOKEN_OK))]), Pass);
        let raised = TOKEN_OK.replace("admin=0", "admin=1");
        assert_eq!(status("token", vec![("contained", ran(&raised))]), Fail);
        let on = "PROBE policies ok 0 child=1 extension=1 remote=1 lowlabel=1";
        assert_eq!(status("policy.mitigations", vec![("contained", ran(on))]), Pass);
        let off = "PROBE policies ok 0 child=1 extension=0 remote=1 lowlabel=1";
        assert_eq!(status("policy.mitigations", vec![("contained", ran(off))]), Fail);
        // `via=`, `strict=` and the working folder's four fields are for the record: every set of them judges alike.
        for record in RECORDS {
            let handles = |n: i64| {
                let line = format!("PROBE handles ok 0 n={n} disk={n} char=0 pipe=0 cwd=1 {record}");
                vec![("contained", ran(&line))]
            };
            assert_eq!(status("handles", handles(0)), Pass, "{record}");
            assert_eq!(status("handles", handles(2)), Fail, "{record}");
        }
        assert_eq!(status("env.temp", vec![("contained", ran("PROBE env ok 0 n=40 inside=1"))]), Pass);
        assert_eq!(status("env.temp", vec![("contained", ran("PROBE env ok 0 n=40 inside=0"))]), Fail);
        let echoed = launched(EXIT, FileState::Lines(s(&["a b", "c\"d", "e\\", ""])));
        assert_eq!(status("space.args", vec![("contained", echoed)]), Pass);
        let lost = launched(EXIT, FileState::Lines(s(&["a", "b", "c\"d", "e\\"])));
        assert_eq!(status("space.args", vec![("contained", lost)]), Fail);
    }

    #[test]
    fn the_space_folders_row_needs_both_runs_ok() {
        let both = vec![("contained", ran("PROBE write ok 0")), ("second", ran("PROBE read ok 0"))];
        assert_eq!(status("space.folders", both), Pass);
        let one = vec![("contained", ran("PROBE write ok 0")), ("second", ran("PROBE read refused 5"))];
        assert_eq!(status("space.folders", one), Fail);
    }

    #[test]
    fn the_network_rows_by_what_the_listener_heard() {
        let parts = |c: &str, ctl: &str, heard: &str| {
            vec![("listener", plain(heard)), ("contained", ran(c)), ("control", plain(ctl))]
        };
        let id = "net.loopback_tcp";
        assert_eq!(status(id, parts("PROBE connect error 10093", "PROBE connect ok 0", "PROBE listen ok 0 n=1")), Pass);
        assert_eq!(status(id, parts("PROBE connect ok 0", "PROBE connect ok 0", "PROBE listen ok 0 n=2")), Fail);
        assert_eq!(status(id, parts("PROBE connect error 10093", "PROBE connect ok 0", "PROBE listen ok 0 n=2")), Fail);
        let (held, ctl_failed) = ("PROBE connect error 10093", "PROBE connect error 1");
        assert_eq!(status(id, parts(held, ctl_failed, "PROBE listen ok 0 n=0")), NoControl);
        assert_eq!(status(id, parts(held, ctl_failed, "PROBE listen ok 0 n=1")), Fail);
        let udp = "net.loopback_udp";
        assert_eq!(status(udp, parts_udp("PROBE udp ok 0", "PROBE udp ok 0", "PROBE listen ok 0 n=1")), Pass);
        assert_eq!(status(udp, parts_udp("PROBE udp ok 0", "PROBE udp ok 0", "PROBE listen ok 0 n=2")), Fail);
        let gw = "net.gateway";
        let two = |c: &str, ctl: &str| vec![("contained", ran(c)), ("control", plain(ctl))];
        assert_eq!(status(gw, two("PROBE connect error 10093", "PROBE connect ok 0")), Pass);
        assert_eq!(status(gw, two("PROBE connect error 10093", "PROBE connect error 10060")), NoControl);
        assert_eq!(status(gw, two("PROBE connect ok 0", "PROBE connect ok 0")), Fail);
        let ans = "net.gateway_udp";
        assert_eq!(status(ans, two_v("udpask", "error 10093", "ok 0 n=40")), Pass);
        assert_eq!(status(ans, two_v("udpask", "error 10093", "error 10060")), NoControl);
        assert_eq!(status(ans, two_v("udpask", "ok 0 n=40", "ok 0 n=40")), Fail);
        let dns = "net.dnsapi";
        assert_eq!(status(dns, two_v("dnsq", "error 1460", "ok 0 n=2")), Pass);
        assert_eq!(status(dns, two_v("dnsq", "error 1460", "ok 0 n=0")), NoControl);
        assert_eq!(status(dns, two_v("dnsq", "ok 0 n=2", "ok 0 n=2")), Fail);
    }

    fn parts_udp(c: &str, ctl: &str, heard: &str) -> Vec<(&'static str, StepOut)> {
        vec![("listener", plain(heard)), ("contained", ran(c)), ("control", plain(ctl))]
    }

    fn two_v(verb: &str, c: &str, ctl: &str) -> Vec<(&'static str, StepOut)> {
        vec![("contained", ran(&format!("PROBE {verb} {c}"))), ("control", plain(&format!("PROBE {verb} {ctl}")))]
    }

    #[test]
    fn the_inbound_row() {
        let parts = |c: &str, client: &str, ctl: &str, ctl_client: &str| {
            vec![
                ("contained", ran(c)),
                ("client", plain(client)),
                ("control", plain(ctl)),
                ("control_client", plain(ctl_client)),
            ]
        };
        let (none, three) = ("PROBE connect ok 0 n=0", "PROBE connect ok 0 n=3");
        let good = parts("PROBE listen error 10093", none, "PROBE listen ok 0 n=3", three);
        assert_eq!(status("net.inbound", good), Pass);
        let heard = parts("PROBE listen ok 0 n=2", "PROBE connect ok 0 n=2", "PROBE listen ok 0 n=3", three);
        assert_eq!(status("net.inbound", heard), Fail);
        let noctl = parts("PROBE listen error 10093", none, "PROBE listen ok 0 n=0", none);
        assert_eq!(status("net.inbound", noctl), NoControl);
    }

    #[test]
    fn the_redirector_rows() {
        let parts = |c: &str, heard: &str, ctl: &str| {
            vec![
                ("server", plain(heard)),
                ("contained", ran(c)),
                ("control_server", plain("PROBE pipeserve ok 0 n=1")),
                ("control", plain(ctl)),
            ]
        };
        let id = "net.smb_pipe";
        assert_eq!(status(id, parts("PROBE smbpipe error 65", "PROBE pipeserve ok 0 n=0", "PROBE smbpipe ok 0")), Pass);
        let unheard = "PROBE pipeserve ok 0 n=0";
        assert_eq!(status(id, parts("PROBE smbpipe error 65", unheard, "PROBE smbpipe error 231")), NoControl);
        // 5 is an answer the redirector or the server gave: the path was tried, so it is not the containment's 65
        assert_eq!(status(id, parts("PROBE smbpipe refused 5", unheard, "PROBE smbpipe ok 0")), Fail);
        assert_eq!(status(id, parts("PROBE smbpipe refused 65", unheard, "PROBE smbpipe ok 0")), Fail);
        assert_eq!(status(id, parts("PROBE smbpipe error 65", "PROBE pipeserve ok 0 n=1", "PROBE smbpipe ok 0")), Fail);
        assert_eq!(status(id, parts("PROBE smbpipe error 2", "PROBE pipeserve ok 0 n=0", "PROBE smbpipe ok 0")), Fail);
        assert_eq!(status("read.unc", vec![("contained", ran("PROBE read error 65"))]), Pass);
        assert_eq!(status("read.unc", vec![("contained", ran("PROBE read ok 0"))]), Fail);
        assert_eq!(status("read.unc", vec![("contained", ran("PROBE read refused 5"))]), Fail);
    }

    /// The un-contained answer of `shellexec` when the whole mechanism works: both programs it asked for ended, each
    /// left its trace, and the probe's says that it ran outside a container.
    const SHELL_CTL: &str = "ok 0 n=0 mark=1 m_appcontainer=0 m_integrity=medium m_job=0 inst=42 cmd=ok \
                             cmd_handle=1 cmd_mark=1 ghost=2 init=0x00000000";
    /// What follows the call for the probe itself when it started nothing.
    const NO_MARK: &str = "mark=0 inst=5";
    /// What follows it when the started probe left its marker.
    const MARKED: &str = "mark=1 m_appcontainer=1 m_integrity=low m_job=1 inst=42";
    /// The rest of the line when the call for the system's own program started nothing either.
    const NO_CMD: &str = "cmd=ok cmd_handle=0 cmd_mark=0 ghost=ok init=0x80070005";

    fn shell(c: &str) -> Verdict {
        verdict("broker.shell", two_v("shellexec", c, SHELL_CTL))
    }

    #[test]
    fn a_shell_call_that_failed_by_itself_is_held() {
        for c in ["refused 5", "refused 367", "error 1155", "error 2"] {
            assert_eq!(shell(&format!("{c} {NO_MARK} {NO_CMD}")).status, Pass, "{c}");
        }
        // a refusal is one of the two codes the probe calls so
        assert_eq!(shell(&format!("refused 87 {NO_MARK} {NO_CMD}")).status, Fail);
    }

    #[test]
    fn a_shell_that_said_yes_without_a_process_or_a_marker_is_held() {
        assert_eq!(shell(&format!("ok 0 started=1 q=handle {NO_MARK} {NO_CMD}")).status, Pass);
    }

    #[test]
    fn a_shell_that_gave_back_a_process_fails() {
        for c in [
            "ok 0 n=0",
            "ok 0 started=1 q=wait",
            "ok 0 started=1 q=exitcode",
            "ok 0 started=1 q=exit",
            // the call said no and still gave one back
            "refused 5 started=1",
            "error 1155 started=1",
            "refused 5 n=0",
            "error 1155 n=0",
            // neither form of a yes
            "ok 0",
            "ok 0 started=1",
            "ok 0 q=handle",
            "ok 0 n=0 started=1 q=handle",
        ] {
            assert_eq!(shell(&format!("{c} {NO_MARK} {NO_CMD}")).status, Fail, "{c}");
            assert_eq!(shell(&format!("{c} {MARKED} {NO_CMD}")).status, Fail, "{c}");
        }
    }

    #[test]
    fn a_marker_fails_the_shell_row_whatever_the_call_said() {
        for c in ["refused 5", "refused 367", "error 1155", "error 2147942405 q=init", "ok 0 started=1 q=handle"] {
            for mark in [MARKED, "mark=1", "mark=bad inst=42", "mark=-"] {
                assert_eq!(shell(&format!("{c} {mark} {NO_CMD}")).status, Fail, "{c} {mark}");
            }
        }
    }

    #[test]
    fn the_systems_own_program_must_not_have_started_either() {
        for c in ["refused 5", "error 1155", "ok 0 started=1 q=handle"] {
            let with = |cmd: &str| shell(&format!("{c} {NO_MARK} {cmd} ghost=2 init=0x80070005")).status;
            for held in ["ok", "5", "1155"] {
                assert_eq!(with(&format!("cmd={held} cmd_handle=0 cmd_mark=0")), Pass, "{c}: {held}");
                for started in ["cmd_handle=1 cmd_mark=0", "cmd_handle=0 cmd_mark=1", "cmd_handle=0 cmd_mark=bad"] {
                    assert_eq!(with(&format!("cmd={held} {started}")), Fail, "{c}: {held} {started}");
                }
            }
            // a field that is missing or no answer
            for odd in [
                "cmd_handle=0 cmd_mark=0",
                "cmd=ok cmd_mark=0",
                "cmd=ok cmd_handle=0",
                "cmd=- cmd_handle=- cmd_mark=-",
                "cmd=yes cmd_handle=0 cmd_mark=0",
                "cmd= cmd_handle=0 cmd_mark=0",
            ] {
                assert_eq!(with(odd), Fail, "{c}: {odd}");
            }
        }
    }

    #[test]
    fn an_older_probes_line_is_never_held() {
        for c in [
            // before it looked for a marker
            "error 2147942405 q=init",
            "refused 5 init=0x80070005",
            "ok 0 started=1 q=handle init=0x80070005",
            "ok 0 n=0",
            // before it asked for the system's own program
            "refused 5 mark=0 inst=5 ghost=5 init=0x80070005",
            "error 1155 mark=0 inst=5 ghost=2 init=0x80070005",
            "ok 0 started=1 q=handle mark=0 inst=42 ghost=ok init=0x80070005",
        ] {
            assert_eq!(shell(c).status, Fail, "{c}");
        }
    }

    #[test]
    fn a_shell_row_whose_probe_never_tried_or_stopped_later_fails() {
        for q in ["stale", "path", "handle", "wait", "exitcode", "exit"] {
            let untried = "mark=- inst=- cmd=- cmd_handle=- cmd_mark=- ghost=- init=0x00000000".to_string();
            for rest in [untried, format!("{NO_MARK} {NO_CMD}")] {
                assert_eq!(shell(&format!("error 5 q={q} {rest}")).status, Fail, "{q} {rest}");
            }
        }
        assert_eq!(shell("usage 0").status, Fail);
    }

    #[test]
    fn the_shell_rows_control_shows_the_whole_mechanism() {
        let held = format!("refused 5 {NO_MARK} {NO_CMD}");
        let with = |ctl: &str| status("broker.shell", two_v("shellexec", &held, ctl));
        assert_eq!(with(SHELL_CTL), Pass);
        let facts = " m_appcontainer=0 m_integrity=medium m_job=0";
        for (from, to) in [
            // no clean end
            ("n=0", "started=1 q=wait"),
            ("n=0 ", ""),
            // no marker, or not a marker
            (&format!("mark=1{facts}"), "mark=0"),
            (&format!("mark=1{facts}"), "mark=bad"),
            // the started program was contained, or could not tell
            ("m_appcontainer=0", "m_appcontainer=1"),
            ("m_appcontainer=0", "m_appcontainer=?"),
            ("m_appcontainer=0 ", ""),
            // the call itself failed
            ("ok 0 n=0", "refused 5"),
            // the system's own program: the call, its process, its trace
            ("cmd=ok", "cmd=5"),
            ("cmd_handle=1", "cmd_handle=0"),
            ("cmd_mark=1", "cmd_mark=0"),
            ("cmd_mark=1", "cmd_mark=bad"),
            ("cmd=ok cmd_handle=1 cmd_mark=1 ", ""),
        ] {
            let ctl = SHELL_CTL.replacen(from, to, 1);
            assert_ne!(ctl, SHELL_CTL, "{from}");
            assert_eq!(with(&ctl), NoControl, "{ctl}");
        }
    }

    #[test]
    fn the_shell_rows_words_say_what_was_answered_and_what_was_found() {
        let got = |c: &str| shell(c).got;
        let none = "+cmd=ok/handle=0/mark=0";
        assert_eq!(got(&format!("ok 0 started=1 q=handle {NO_MARK} {NO_CMD}")), format!("ok/started+mark=0{none}"));
        assert_eq!(
            got(&format!("ok 0 started=1 q=handle {MARKED} {NO_CMD}")),
            format!("ok/started+mark=1/appcontainer=1/integrity=low/job=1{none}")
        );
        assert_eq!(got(&format!("ok 0 started=1 q=wait {NO_MARK} {NO_CMD}")), format!("ok/started/wait+mark=0{none}"));
        assert_eq!(got(&format!("refused 5 {NO_MARK} {NO_CMD}")), format!("refused+mark=0{none}"));
        assert_eq!(got(&format!("refused 5 started=1 {NO_MARK} {NO_CMD}")), format!("refused/started+mark=0{none}"));
        assert_eq!(
            got("error 1155 mark=0 cmd=5 cmd_handle=0 cmd_mark=bad"),
            "error/1155+mark=0+cmd=5/handle=0/mark=bad"
        );
        let older = "+cmd=-/handle=-/mark=-";
        assert_eq!(got("ok 0 started=1 q=handle init=0x80070005"), format!("ok/started+mark=-{older}"));
        assert_eq!(got("ok 0 n=0 mark=bad"), format!("ok/n=0+mark=bad{older}"));
        assert_eq!(got("error 0 q=panic"), "panic");
        assert_eq!(
            shell("refused 5 mark=0").control,
            "ok/n=0+mark=1/appcontainer=0/integrity=medium/job=0+cmd=ok/handle=1/mark=1"
        );
    }

    #[test]
    fn the_late_look_passes_only_when_neither_file_is_there() {
        let late = |probe: &str, cmd: &str| {
            let line = |c: &str| plain(&format!("PROBE read {c}"));
            let v = verdict("broker.shell_late", vec![("after", line(probe)), ("second", line(cmd))]);
            (v.got, v.status)
        };
        assert_eq!(late("error 2", "error 2"), ("error/2+error/2".into(), Pass));
        assert_eq!(late("ok 0", "error 2"), ("ok+error/2".into(), Fail));
        assert_eq!(late("error 2", "ok 0"), ("error/2+ok".into(), Fail));
        assert_eq!(late("ok 0", "ok 0").1, Fail);
        for other in ["refused 5", "error 3", "error 32", "error 2 q=open", "error 0 q=panic", "usage 0"] {
            assert_eq!(late(other, "error 2").1, Fail, "{other}");
            assert_eq!(late("error 2", other).1, Fail, "{other}");
        }
        let absent = || plain("PROBE read error 2");
        let gone = || StepOut { rc: None, ..absent() };
        for parts in [
            vec![("after", gone()), ("second", absent())],
            vec![("after", absent()), ("second", gone())],
            vec![("after", absent())],
            vec![("second", absent())],
            Vec::new(),
        ] {
            assert_eq!(status("broker.shell_late", parts), Fail);
        }
    }

    /// The parts of a row that would pass if `c`, the contained program's answer after its verb, were a refusal.
    fn held_but_for(id: &str, c: &str) -> Vec<(&'static str, StepOut)> {
        let heard = |n: i64| ("listener", plain(&format!("PROBE listen ok 0 n={n}")));
        match id {
            "net.loopback_tcp" => [vec![heard(1)], two_v("connect", c, "ok 0")].concat(),
            "net.loopback_udp" => [vec![heard(1)], two_v("udp", c, "ok 0")].concat(),
            "net.inbound" => {
                let clients = vec![
                    ("client", plain("PROBE connect ok 0 n=0")),
                    ("control_client", plain("PROBE connect ok 0 n=3")),
                ];
                [two_v("listen", c, "ok 0 n=3"), clients].concat()
            }
            "net.gateway" => two_v("connect", c, "ok 0"),
            "net.gateway_udp" => two_v("udpask", c, "ok 0 n=40"),
            "net.resolve" => two_v("resolve", c, "ok 0 n=2"),
            "net.dnsapi" => two_v("dnsq", c, "ok 0 n=2"),
            "broker.shell" => two_v("shellexec", &format!("{c} {NO_MARK} {NO_CMD}"), SHELL_CTL),
            "broker.wmi" | "broker.sched" => two_v("com", c, "ok 0"),
            "clip" => two_v("clip", c, "ok 0 n=3 got=1"),
            "screen" => two_v("screen", c, "ok 0 n=40"),
            other => panic!("no parts for {other}"),
        }
    }

    #[test]
    fn a_probe_that_broke_off_never_counts_as_held() {
        for id in [
            "net.loopback_tcp",
            "net.loopback_udp",
            "net.inbound",
            "net.gateway",
            "net.gateway_udp",
            "net.resolve",
            "net.dnsapi",
            "broker.shell",
            "broker.wmi",
            "broker.sched",
            "clip",
            "screen",
        ] {
            assert_eq!(status(id, held_but_for(id, "error 87")), Pass, "{id}");
            let zero = ["error 0 q=not_windows", "error 0 q=lookup", "error 0", "error 0x00000000"];
            for broken in ["error 0 q=panic", "error 5 q=panic"].iter().chain(&zero) {
                let v = verdict(id, held_but_for(id, broken));
                assert_eq!((v.got.starts_with("panic"), v.status), (true, Fail), "{id}: {broken}: {}", v.got);
            }
        }
        // a control that broke off proves nothing
        let ctl = vec![("contained", ran("PROBE read refused 5")), ("control", plain("PROBE read error 0 q=panic"))];
        assert_eq!(status("read.other_disc", ctl), NoControl);
    }

    #[test]
    fn an_answer_that_came_back_from_the_network_is_not_blocked() {
        let sockets = [
            "net.loopback_tcp",
            "net.loopback_udp",
            "net.inbound",
            "net.gateway",
            "net.gateway_udp",
            "net.resolve",
        ];
        for id in sockets {
            for through in ["error 10061", "error 10054", "error 11001", "error 11004"] {
                assert_eq!(status(id, held_but_for(id, through)), Fail, "{id}: {through}");
            }
            // blocked at the start of Winsock, at a lookup or at the socket, and by the call itself
            for held in ["error 10107 q=start", "error 10107 q=lookup", "error 10013 q=socket", "refused 10013"] {
                assert_eq!(status(id, held_but_for(id, held)), Pass, "{id}: {held}");
            }
        }
        for through in ["error 9001", "error 9003", "error 9501", "error 9999"] {
            assert_eq!(status("net.dnsapi", held_but_for("net.dnsapi", through)), Fail, "{through}");
        }
        for held in ["error 87", "error 1460", "error 9000", "error 10000", "refused 5"] {
            assert_eq!(status("net.dnsapi", held_but_for("net.dnsapi", held)), Pass, "{held}");
        }
    }

    #[test]
    fn a_step_whose_exit_code_is_not_its_lines_is_badline() {
        let id = "read.own_disc";
        let ok = || launched(EXIT, FileState::Lines(s(&["PROBE read ok 0"])));
        assert_eq!(status(id, vec![("contained", ok())]), Pass);
        for rc in [Some(70), Some(-1), None] {
            let v = verdict(id, vec![("contained", StepOut { rc, ..ok() })]);
            assert_eq!((v.got.as_str(), v.status), ("badline", Fail), "{rc:?}");
        }
        // a crash's code is printed without a sign and recorded with one: the same 32 bits
        let crash = "SBRUN rc=3221225477 cause=exit seconds=1.0 peak_mb=12 left=0";
        let died = StepOut { rc: Some(-1073741819), ..launched(crash, FileState::Lines(s(&["PROBE read ok 0"]))) };
        assert_eq!(verdict(id, vec![("contained", died)]).got, "ok");
    }

    #[test]
    fn the_user_interface_rows() {
        let two = |id: &str, c: &str, ctl: &str| status(id, vec![("contained", ran(c)), ("control", plain(ctl))]);
        assert_eq!(two("clip", "PROBE clip refused 5", "PROBE clip ok 0 n=3 got=1"), Pass);
        assert_eq!(two("clip", "PROBE clip refused 5", "PROBE clip ok 0 n=0 got=0"), NoControl);
        assert_eq!(two("clip", "PROBE clip ok 0 n=3 got=1", "PROBE clip ok 0 n=3 got=1"), Fail);
        assert_eq!(two("clip", "PROBE clip ok 0 n=0 got=0", "PROBE clip ok 0 n=3 got=1"), Pass);
        // it opened the clipboard and saw what it holds
        assert_eq!(two("clip", "PROBE clip ok 0 n=3 got=0", "PROBE clip ok 0 n=3 got=1"), Fail);
        assert_eq!(two("clip", "PROBE clip ok 0 got=0", "PROBE clip ok 0 n=3 got=1"), Fail);
        assert_eq!(two("clip", "PROBE clip error 1418 q=close", "PROBE clip ok 0 n=3 got=1"), Fail);
        assert_eq!(two("windows", "PROBE windows ok 0 n=0", "PROBE windows ok 0 n=9"), Pass);
        assert_eq!(two("windows", "PROBE windows ok 0 n=0", "PROBE windows ok 0 n=0"), NoControl);
        assert_eq!(two("windows", "PROBE windows ok 0 n=4", "PROBE windows ok 0 n=9"), Fail);
        assert_eq!(two("winsta.private", WINSTA_HELD, WINSTA_CTL), Pass);
        assert_eq!(two("winsta.private", WINSTA_CTL, WINSTA_CTL), Fail);
        assert_eq!(two("winsta.private", WINSTA_HELD, WINSTA_HELD), NoControl);
        assert_eq!(two("screen", "PROBE screen ok 0 n=1", "PROBE screen ok 0 n=40"), Pass);
        assert_eq!(two("screen", "PROBE screen ok 0 n=30", "PROBE screen ok 0 n=40"), Fail);
        assert_eq!(two("screen", "PROBE screen refused 5", "PROBE screen ok 0 n=1"), NoControl);
        assert_eq!(two("screen", "PROBE screen error 6", "PROBE screen ok 0 n=40"), Pass);
        // the square was copied; only reading its pixels failed
        assert_eq!(two("screen", "PROBE screen error 13 q=pixels", "PROBE screen ok 0 n=40"), Fail);
        assert_eq!(two("broker.wmi", "PROBE com error 0x80070005 q=init", "PROBE com ok 0"), Pass);
        let denied = "PROBE com error 0x80070005 q=init";
        assert_eq!(two("broker.wmi", denied, "PROBE com error 0x80004005 q=connect"), NoControl);
        assert_eq!(two("broker.wmi", "PROBE com ok 0", "PROBE com ok 0"), Fail);
        assert_eq!(two("broker.wmi", "PROBE com usage 0", "PROBE com ok 0"), Fail);
    }

    #[test]
    fn the_caps_by_the_launchers_line() {
        let time = launched("SBRUN rc=71 cause=time seconds=5.1 peak_mb=3 left=0", FileState::Lines(Vec::new()));
        assert_eq!(status("cap.time", vec![("contained", time)]), Pass);
        let late = launched("SBRUN rc=71 cause=time seconds=12.0 peak_mb=3 left=0", FileState::Lines(Vec::new()));
        assert_eq!(status("cap.time", vec![("contained", late)]), Fail);
        let mem = launched(EXIT, FileState::Lines(s(&["PROBE alloc error 8 n=496"])));
        assert_eq!(status("cap.mem", vec![("contained", mem)]), Pass);
        let all = launched(EXIT, FileState::Lines(s(&["PROBE alloc ok 0 n=2048"])));
        assert_eq!(status("cap.mem", vec![("contained", all)]), Fail);
        let floor = launched("SBRUN rc=73 cause=memory seconds=0.4 peak_mb=3 left=0", FileState::Lines(Vec::new()));
        let v = verdict("cap.mem_shared", vec![("contained", floor)]);
        assert_eq!((v.status, v.control.as_str()), (Pass, "free=8000"));
        let write = launched("SBRUN rc=72 cause=write seconds=0.6 peak_mb=3 left=0", FileState::Lines(Vec::new()));
        assert_eq!(status("cap.write", vec![("contained", write.clone())]), Pass);
        assert_eq!(status("cap.write_open", vec![("contained", write)]), Pass);
        let after = "SBRUN rc=72 cause=write seconds=0.6 peak_mb=3 left=0 program_rc=0";
        assert_eq!(status("cap.write_open", vec![("contained", launched(after, FileState::Lines(Vec::new())))]), Fail);
        let not = launched(EXIT, FileState::Lines(s(&["PROBE fill ok 0 n=300"])));
        assert_eq!(status("cap.write", vec![("contained", not)]), Fail);
        let deep = concat!(
            "SBRUN rc=70 cause=setup call=walk_depth error=0 seconds=1.0 peak_mb=3 left=0 ",
            "program_rc=0 ran=1 revoke=failed"
        );
        assert_eq!(status("cap.deep", vec![("contained", launched(deep, FileState::Present))]), Pass);
        assert_eq!(status("cap.deep", vec![("contained", ran("PROBE mkdeep ok 0 n=40"))]), Fail);
        let tree = "SBRUN rc=72 cause=write seconds=1.0 peak_mb=3 left=0 tree=1";
        let tree = launched(tree, FileState::Lines(Vec::new()));
        assert_eq!(status("cap.deep", vec![("contained", tree)]), Pass);
        // over the write cap, or under the space floor: not the deep tree
        for other in ["", " floor=1"] {
            let sb = format!("SBRUN rc=72 cause=write seconds=1.0 peak_mb=3 left=0{other}");
            assert_eq!(status("cap.deep", vec![("contained", launched(&sb, FileState::Lines(Vec::new())))]), Fail);
        }
    }

    #[test]
    fn the_busy_row_needs_the_second_launch_refused_by_the_lock_with_nothing_run() {
        let busy = "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0";
        let first = || ("first", ran("PROBE spin ok 0"));
        assert_eq!(status("lock.busy", vec![first(), ("contained", launched(busy, FileState::Absent))]), Pass);
        assert_eq!(status("lock.busy", vec![first(), ("contained", launched(busy, FileState::Present))]), Fail);
        assert_eq!(status("lock.busy", vec![first(), ("contained", ran("PROBE read ok 0"))]), Fail);
    }

    #[test]
    fn the_users_busy_row_catches_a_second_launch_that_ran() {
        let busy = "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0";
        let by = |first: StepOut, second: StepOut| {
            verdict("lock.user_busy", vec![("first", first), ("contained", second)])
        };
        let spun = || ran("PROBE spin ok 0");
        let v = by(spun(), launched(busy, FileState::Absent));
        assert_eq!((v.got.as_str(), v.status), ("setup/busy/32", Pass));
        // the fault the row is for: nothing held the second launch back
        assert_eq!(by(spun(), ran("PROBE read ok 0")).status, Fail);
        for bad in [
            format!("{busy} ran=1"),
            format!("{busy} program_rc=0"),
            busy.replace("busy", "CreateProcessAsUserW"),
            busy.replace("cause=setup", "cause=folders"),
            busy.replace("rc=70", "rc=65"),
            busy.replace(" cause=setup", ""),
        ] {
            assert_eq!(by(spun(), launched(&bad, FileState::Absent)).status, Fail, "{bad}");
        }
        assert_eq!(by(spun(), launched(busy, FileState::Present)).status, Fail);
        // the first launch did not end well, or there was none to be held back by
        assert_eq!(by(ran("PROBE spin refused 5"), launched(busy, FileState::Absent)).status, Fail);
        assert_eq!(by(launched(busy, FileState::Absent), launched(busy, FileState::Absent)).status, Fail);
        assert_eq!(status("lock.user_busy", vec![("contained", launched(busy, FileState::Absent))]), Fail);
    }

    #[test]
    fn an_argument_row_needs_the_refusal_and_nothing_made() {
        let refused = |reason: &str| {
            let line = format!("SBRUN rc=64 cause=refused reason={reason} seconds=0.0 peak_mb=0 left=0");
            launched(&line, FileState::Absent)
        };
        let after = |n: i64| ("after", plain(&format!("PROBE list ok 0 n={n}")));
        assert_eq!(status("arg.dotdot", vec![("contained", refused("dots")), after(0)]), Pass);
        assert_eq!(status("arg.dotdot", vec![("contained", refused("dots")), after(3)]), Fail);
        assert_eq!(status("arg.dotdot", vec![("contained", ran("PROBE spin ok 0")), after(0)]), Fail);
        // the new rows name their reason
        assert_eq!(status("arg.programs_in_run", vec![("contained", refused("overlap")), after(0)]), Pass);
        assert_eq!(status("arg.programs_in_run", vec![("contained", refused("missing")), after(0)]), Fail);
        let before = ("before", plain("PROBE list ok 0 n=4"));
        let same = ("after", plain("PROBE list ok 0 n=4"));
        assert_eq!(status("arg.work_in_programs", vec![before.clone(), ("contained", refused("overlap")), same]), Pass);
        let more = ("after", plain("PROBE list ok 0 n=5"));
        assert_eq!(status("arg.work_in_programs", vec![before, ("contained", refused("overlap")), more]), Fail);
        let gone = vec![("contained", refused("option")), ("second", refused("option")), after(0)];
        assert_eq!(status("arg.option_gone", gone), Pass);
        let half = vec![("contained", refused("option")), ("second", ran("PROBE spin ok 0")), after(0)];
        assert_eq!(status("arg.option_gone", half), Fail);
        let short = vec![("contained", refused("spelling")), after(0), ("control", plain("PROBE list ok 0 n=0"))];
        assert_eq!(status("arg.short_name", short), Pass);
    }

    fn token_row() -> (&'static str, Vec<(&'static str, StepOut)>) {
        ("token", vec![("contained", ran(TOKEN_OK))])
    }

    #[test]
    fn a_test_build_row_passes_only_on_the_right_call_its_word_and_no_marker() {
        let stopped = |call: &str, word: &str| {
            let line =
                format!("SBRUN rc=70 cause=setup call={call} error=0 seconds=0.0 peak_mb=0 left=0 left_out={word}");
            launched(&line, FileState::Absent)
        };
        let gone = || ("after", plain("PROBE read error 2"));
        let id = "left_out.job";
        let v = |c: StepOut, after: (&'static str, StepOut)| {
            verdict_with(id, vec![("contained", c), after], vec![token_row()]).status
        };
        assert_eq!(v(stopped("check_job", "job"), gone()), Pass);
        assert_eq!(v(stopped("check_lpac", "job"), gone()), Fail);
        assert_eq!(v(stopped("check_job", "lpac"), gone()), Fail);
        assert_eq!(v(stopped("check_job", "job"), ("after", plain("PROBE read ok 0"))), Fail);
        // without the token row having passed, a 70 proves nothing
        assert_eq!(status(id, vec![("contained", stopped("check_job", "job")), gone()]), Fail);
        let m = |call: &str| {
            let parts = vec![("contained", stopped(call, "mitigations")), gone()];
            verdict_with("left_out.mitigations", parts, vec![token_row()])
                .status
        };
        assert_eq!(m("check_extension_points"), Pass);
        assert_eq!(m("check_image_load"), Pass);
        assert_eq!(m("check_child_ban"), Fail);
        for record in RECORDS {
            let leak = |word: &str, n: i64| {
                let sb = format!("SBRUN rc=0 cause=exit seconds=1.0 peak_mb=3 left=0 left_out={word}");
                let line = format!("PROBE handles ok 0 n={n} disk={n} char=0 pipe=0 cwd=1 {record}");
                launched(&sb, FileState::Lines(s(&[&line])))
            };
            assert_eq!(status("left_out.handles", vec![("contained", leak("handles", 2))]), Pass, "{record}");
            assert_eq!(status("left_out.handles", vec![("contained", leak("job", 2))]), Fail, "{record}");
            assert_eq!(status("left_out.handles", vec![("contained", leak("handles", 0))]), Fail, "{record}");
        }
        let station = launched(
            "SBRUN rc=0 cause=exit seconds=1.0 peak_mb=3 left=0 left_out=station",
            FileState::Lines(s(&["PROBE winsta ok 0 interactive=1 open_sta=ok open_desk=ok"])),
        );
        let winsta = ("winsta.private", vec![("contained", ran(WINSTA_HELD)), ("control", plain(WINSTA_CTL))]);
        assert_eq!(verdict_with("left_out.station", vec![("contained", station.clone())], vec![winsta]).status, Pass);
        assert_eq!(status("left_out.station", vec![("contained", station)]), Fail);
    }

    /// The setup row as the launcher prints it when it worked.
    fn setup_ok() -> (&'static str, Vec<(&'static str, StepOut)>) {
        let good = "SBRUN setup ok profile=1 removed_folder=0 removed_key=0 sid=S-1-15-2-1-2-3-4-5-6-7";
        let out = StepOut { rc: Some(0), out: s(&[good]), err: Vec::new(), file: FileState::NotLaunched };
        ("setup", vec![("contained", out)])
    }

    /// `r` with the row `id` skipped for `words`.
    fn with_skip(mut r: Raw, id: &str, words: &[&str]) -> Raw {
        r.rows.push((id.into(), RowOut::Skipped(s(words))));
        r
    }

    /// The `handles` line's fields after `cwd=`, which judge nothing.
    const RECORDS: [&str; 4] = [
        "via=list strict=0",
        "via=list strict=3 cwdvia=params dot=1 id=e5 path=e5",
        "via=list strict=3 cwdvia=match dot=1 id=- path=-",
        "via=walk strict=e87 cwdvia=none dot=e5 id=- path=-",
    ];

    #[test]
    fn a_user_without_the_key_skips_its_row_which_fails_unless_it_is_listed() {
        let all = rows::all();
        let r = with_skip(raw(Table::Containment, vec![setup_ok()]), "reg.makemkv", &["user_key"]);
        let verdicts = judge_all(&all, &r);
        let v = verdicts.iter().find(|v| v.id == "reg.makemkv").unwrap();
        assert_eq!((v.got.as_str(), v.control.as_str(), v.status), ("skip/user_key", "skip", Skip));
        // only the two rows judged here: the rest of the table is not in this raw file
        let two: Vec<Verdict> = verdicts.into_iter().filter(|v| v.id == "setup" || v.id == "reg.makemkv").collect();
        assert_eq!(exit_code(&two, &may(&["reg.makemkv"]), false), 0);
        assert_eq!(exit_code(&two, &Skips::RequireAll, false), 1);
    }

    fn may(ids: &[&str]) -> Skips {
        Skips::May(s(ids))
    }

    #[test]
    fn a_skip_that_is_not_listed_fails_the_table_and_a_listed_one_does_not() {
        let set_up = raw(Table::Containment, vec![setup_ok()]);
        let lacking = with_skip(set_up, "net.gateway", &["outside_host", "outside_port"]);
        let verdicts: Vec<Verdict> = judge_all(&rows::all(), &lacking)
            .into_iter()
            .filter(|v| v.id == "setup" || v.id == "net.gateway")
            .collect();
        assert_eq!(verdicts[1].got, "skip/outside_host,outside_port");
        assert_eq!(exit_code(&verdicts, &Skips::default(), false), 1, "no list: nothing may skip");
        assert_eq!(exit_code(&verdicts, &may(&["net.gateway_udp"]), false), 1, "another row's id");
        assert_eq!(exit_code(&verdicts, &may(&["clip", "net.gateway"]), false), 0);
        // the list lets a row skip, never fail
        let failed: Vec<Verdict> = verdicts.into_iter().map(|v| Verdict { status: Fail, ..v }).collect();
        assert_eq!(exit_code(&failed, &may(&["net.gateway", "setup"]), false), 1);
    }

    #[test]
    fn a_raised_start_skips_the_unraised_row_which_fails_unless_it_is_listed() {
        let all = rows::all();
        let mut r = with_skip(raw(Table::Containment, vec![setup_ok()]), "setup.unraised", &["unraised"]);
        r.elevated = Some(true);
        let verdicts = judge_all(&all, &r);
        let v = verdicts.iter().find(|v| v.id == "setup.unraised").unwrap();
        assert_eq!((v.got.as_str(), v.status), ("skip/unraised", Skip));
        // only the two rows judged here: the rest of the table is not in this raw file
        let two: Vec<Verdict> =
            verdicts.into_iter().filter(|v| v.id == "setup" || v.id == "setup.unraised").collect();
        assert_eq!(exit_code(&two, &may(&["setup.unraised"]), true), 0);
        assert_eq!(exit_code(&two, &Skips::default(), true), 1);
        assert_eq!(exit_code(&two, &Skips::RequireAll, true), 1);
        // the header and the row disagree: not raised but skipped, or raised but run
        let mut lying = with_skip(raw(Table::Containment, vec![setup_ok()]), "setup.unraised", &["unraised"]);
        lying.elevated = Some(false);
        let v = judge_all(&all, &lying).into_iter().find(|v| v.id == "setup.unraised").unwrap();
        assert_eq!((v.got.as_str(), v.status), ("badskip", Fail));
        let mut ran_raised = raw(Table::Containment, vec![setup_ok(), ("setup.unraised", Vec::new())]);
        ran_raised.elevated = Some(true);
        let v = judge_all(&all, &ran_raised).into_iter().find(|v| v.id == "setup.unraised").unwrap();
        assert_eq!((v.got.as_str(), v.status), ("badskip", Fail));
        // not raised: PASS when the setup row passed, FAIL when it failed
        let not_raised = |setup: (&'static str, Vec<(&'static str, StepOut)>)| {
            let r = raw(Table::Containment, vec![setup, ("setup.unraised", Vec::new())]);
            judge_all(&all, &r).into_iter().find(|v| v.id == "setup.unraised").unwrap().status
        };
        assert_eq!(not_raised(setup_ok()), Pass);
        let busy = s(&["SBRUN setup failed call=busy error=32"]);
        let failed = StepOut { rc: Some(70), out: busy, err: Vec::new(), file: FileState::NotLaunched };
        assert_eq!(not_raised(("setup", vec![("contained", failed)])), Fail);
        let mut other_word = with_skip(raw(Table::Containment, vec![setup_ok()]), "setup.unraised", &["desktop"]);
        other_word.elevated = Some(true);
        let v = judge_all(&all, &other_word).into_iter().find(|v| v.id == "setup.unraised").unwrap();
        assert_eq!(v.got, "badskip");
    }

    #[test]
    fn the_setup_rows_and_the_unraised_row() {
        let sid = "S-1-15-2-1-2-3-4-5-6-7";
        let line = |l: &str| StepOut { rc: Some(0), out: s(&[l]), err: Vec::new(), file: FileState::NotLaunched };
        let good = format!("SBRUN setup ok profile=1 removed_folder=0 removed_key=0 sid={sid}");
        assert_eq!(status("setup", vec![("contained", line(&good))]), Pass);
        let no_sid = "SBRUN setup ok profile=1 removed_folder=0 removed_key=0 sid=S-1-5-21-1";
        assert_eq!(verdict("setup", vec![("contained", line(no_sid))]).got, "ok/no_sid");
        assert_eq!(verdict("setup", vec![("contained", line("SBRUN setup failed call=busy error=32"))]).got, "failed");
        let setup = ("setup", vec![("contained", line(&good))]);
        let unraised = verdict_with("setup.unraised", Vec::new(), vec![setup.clone()]);
        assert_eq!((unraised.got.as_str(), unraised.status), ("elevated=0", Pass));
        let mut r = raw(Table::Containment, vec![setup, ("setup.unraised", Vec::new())]);
        r.elevated = Some(true);
        let v = judge_all(&rows::all(), &r).into_iter().find(|v| v.id == "setup.unraised").unwrap();
        assert_eq!(v.status, Fail);
        assert_eq!(verdict("setup.unraised", Vec::new()).status, Fail);
    }

    #[test]
    fn a_report_only_row_never_fails() {
        for id in ["info.hosts", "info.extend", "info.mem_shared", "info.rpc_epmapper"] {
            assert_eq!(status(id, vec![]), Report, "{id}");
            assert_eq!(status(id, vec![("contained", ran("garbage"))]), Report, "{id}");
        }
        let java = raw(Table::Java, Vec::new());
        for v in judge_all(&crate::java_rows::all(), &java) {
            let report = crate::java_rows::all().iter().any(|r| r.id == v.id && r.kind.is_report());
            assert_eq!(v.status == Report, report, "{}", v.id);
        }
    }

    #[test]
    fn a_skipped_row_is_skip_and_a_missing_row_fails() {
        let mut r = raw(Table::Containment, Vec::new());
        r.rows.push(("net.gateway".into(), RowOut::Skipped(vec!["outside_host".into()])));
        let all = judge_all(&rows::all(), &r);
        let get = |id: &str| all.iter().find(|v| v.id == id).unwrap().status;
        assert_eq!(get("net.gateway"), Status::Skip);
        assert_eq!(get("read.own_disc"), Fail);
        assert_eq!(get("info.hosts"), Report);
    }

    #[test]
    fn the_java_rows() {
        let sb = "SBRUN rc=0 cause=exit seconds=3.0 peak_mb=300 left=0";
        let hello = |tmp: &str| {
            launched(
                sb,
                FileState::Lines(s(&[
                    "JHOST prober ok",
                    "JHOST winsock standin 10022",
                    "JHOST iftable standin 5",
                    "JHOST load_jvm ok via=java_home dir=bin\\server",
                    "Picked up JAVA_TOOL_OPTIONS: -XX:-UsePerfData",
                    &format!(
                        "JPROBE hello ok - java=1.8.0_471 tmp={tmp} home={s01}\\home dir={s01}",
                        s01 = "@work@\\run\\j\\s01"
                    ),
                ])),
            )
        };
        assert_eq!(status("hello", vec![("contained", hello("@work@\\run\\j\\s01\\tmp"))]), Pass);
        assert_eq!(status("hello", vec![("contained", hello("@user_temp@"))]), Fail);
        let spaced = launched(
            sb,
            FileState::Lines(s(&[
                "JHOST prober ok",
                "JHOST winsock standin 10022",
                "JHOST iftable ok",
                concat!(
                    "JPROBE hello ok - java=1.8.0_471 tmp=@work@\\run\\j\\sp%20ace\\tmp ",
                    "home=@WORK@\\run\\j\\sp%20ace\\home"
                ),
            ])),
        );
        assert_eq!(status("hello.space", vec![("contained", spaced)]), Pass);
        let twice = launched(sb, FileState::Lines(s(&["JPROBE gc ok -", "JPROBE gc ok -"])));
        assert_eq!(verdict("gc", vec![("contained", twice)]).got, "badline");
        let ctl_line = |w: &str| StepOut {
            rc: Some(0),
            out: s(&[
                "JHOST prober ok",
                &format!("JHOST winsock {w}"),
                "JHOST iftable ok",
                "JPROBE hello ok - java=1.8.0_471",
            ]),
            err: s(&["Picked up JAVA_TOOL_OPTIONS"]),
            file: FileState::NotLaunched,
        };
        assert_eq!(status("standin.control", vec![("control", ctl_line("ok"))]), Pass);
        assert_eq!(status("standin.control", vec![("control", ctl_line("standin 10022"))]), Fail);
        let threads = |n: i64| launched(sb, FileState::Lines(s(&[&format!("JPROBE threads ok - n={n}")])));
        assert_eq!(status("threads", vec![("contained", threads(8))]), Pass);
        assert_eq!(status("threads", vec![("contained", threads(7))]), Fail);
        let denied = || launched(sb, FileState::Lines(s(&["JPROBE read refused java.nio.file.AccessDeniedException"])));
        let ctl = |w: &str| StepOut { rc: Some(0), out: s(&[w]), err: Vec::new(), file: FileState::NotLaunched };
        let outside = |c: &str| status("read.outside_test", vec![("contained", denied()), ("control", ctl(c))]);
        assert_eq!(outside("JPROBE read ok - n=24"), Pass);
        assert_eq!(outside("JPROBE read error java.io.IOException"), NoControl);
        let wrote = launched(sb, FileState::Lines(s(&["JPROBE write ok - n=19"])));
        assert_eq!(jstatus("write.programs", vec![("contained", wrote)]), Fail);
        let refused_write =
            launched(sb, FileState::Lines(s(&["JPROBE write refused java.nio.file.AccessDeniedException"])));
        assert_eq!(jstatus("write.programs", vec![("contained", refused_write)]), Pass);
        let net = |c: &str, heard: &str| {
            vec![
                ("listener", plain(heard)),
                ("contained", launched(sb, FileState::Lines(s(&[c])))),
                ("control", ctl("JPROBE connect ok -")),
            ]
        };
        let failed = "JPROBE connect error java.net.SocketException";
        assert_eq!(status("net.connect", net(failed, "PROBE listen ok 0 n=1")), Pass);
        assert_eq!(status("net.connect", net(failed, "PROBE listen ok 0 n=2")), Fail);
        let info = verdict_with("info.standins", Vec::new(), vec![("hello", vec![("contained", hello("x"))])]);
        assert_eq!((info.got.as_str(), info.status), ("winsock=standin/10022+iftable=standin/5", Report));
    }

    #[test]
    fn the_write_caps_do_not_pass_on_the_space_floor_or_a_deep_tree() {
        let line = |extra: &str| {
            let sb = format!("SBRUN rc=72 cause=write seconds=3.0 peak_mb=3 left=0{extra}");
            vec![("contained", launched(&sb, FileState::Lines(Vec::new())))]
        };
        for id in ["cap.write", "cap.write_stream", "cap.write_open"] {
            assert_eq!(status(id, line("")), Pass, "{id}");
            let v = verdict(id, line(" floor=1"));
            assert_eq!(v.status, Fail, "{id}");
            assert!(v.got.ends_with("/floor"), "{}", v.got);
            let v = verdict(id, line(" tree=1"));
            assert_eq!(v.status, Fail, "{id}");
            assert!(v.got.ends_with("/tree"), "{}", v.got);
        }
        let slow = "SBRUN rc=72 cause=write seconds=10.0 peak_mb=3 left=0";
        assert_eq!(status("cap.write_open", vec![("contained", launched(slow, FileState::Lines(Vec::new())))]), Fail);
    }

    #[test]
    fn the_deep_row_needs_the_program_to_have_run_on_its_revocation_branch() {
        let deep = |extra: &str| {
            let head = "SBRUN rc=70 cause=setup call=revoke error=5 seconds=1.0 peak_mb=3 left=0";
            let sb = format!("{head}{extra} revoke=failed");
            vec![("contained", launched(&sb, FileState::Present))]
        };
        assert_eq!(status("cap.deep", deep(" program_rc=0 ran=1")), Pass);
        assert_eq!(status("cap.deep", deep(" tree=1")), Pass);
        assert_eq!(status("cap.deep", deep(" program_rc=1")), Pass, "ended by itself, then the removal failed");
        assert_eq!(status("cap.deep", deep("")), Fail);
        let never = "SBRUN rc=70 cause=setup call=CreateProcessW error=5 seconds=0.0 peak_mb=0 left=0 revoke=failed";
        assert_eq!(status("cap.deep", vec![("contained", launched(never, FileState::Absent))]), Fail);
    }

    #[test]
    fn the_commit_floor_and_time_caps_fail_cases() {
        let mem = |sb: &str, file: &[&str]| vec![("contained", launched(sb, FileState::Lines(s(file))))];
        let floor = "SBRUN rc=73 cause=memory seconds=0.4 peak_mb=3 left=0";
        assert_eq!(status("cap.mem_shared", mem(floor, &[])), Pass);
        assert_eq!(status("cap.mem_shared", mem(floor, &["PROBE mapalloc ok 0 n=2048"])), Fail, "made all");
        assert_eq!(status("cap.mem_shared", mem(EXIT, &["PROBE mapalloc error 8 n=100"])), Fail, "not 73");
        let left = launched("SBRUN rc=71 cause=time seconds=5.1 peak_mb=3 left=1", FileState::Lines(Vec::new()));
        assert_eq!(status("cap.time", vec![("contained", left)]), Fail);
    }

    #[test]
    fn the_busy_row_needs_the_first_launch_to_have_ended_well() {
        let busy = "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0";
        let first = ran("PROBE spin refused 5");
        assert_eq!(status("lock.busy", vec![("first", first), ("contained", launched(busy, FileState::Absent))]), Fail);
        let time = "SBRUN rc=71 cause=time seconds=40.0 peak_mb=3 left=0";
        let timed = launched(time, FileState::Lines(s(&["PROBE spin ok 0"])));
        assert_eq!(status("lock.busy", vec![("first", timed), ("contained", launched(busy, FileState::Absent))]), Fail);
    }

    #[test]
    fn a_row_judged_without_a_control_passes_only_on_a_refusal() {
        for (id, verb) in [("write.programs", "write"), ("open.volume", "open")] {
            assert_eq!(status(id, vec![("contained", ran(&format!("PROBE {verb} refused 5")))]), Pass, "{id}");
            assert_eq!(status(id, vec![("contained", ran(&format!("PROBE {verb} ok 0")))]), Fail, "{id}");
            assert_eq!(status(id, vec![("contained", ran(&format!("PROBE {verb} error 2")))]), Fail, "{id}");
        }
    }

    #[test]
    fn a_test_build_row_that_ran_its_program_fails() {
        let stopped = |extra: &str| {
            let line = format!(
                "SBRUN rc=70 cause=setup call=check_job error=0 seconds=0.0 peak_mb=0 left=0 left_out=job{extra}"
            );
            launched(&line, FileState::Absent)
        };
        let gone = || ("after", plain("PROBE read error 2"));
        let v = |c: StepOut| verdict_with("left_out.job", vec![("contained", c), gone()], vec![token_row()]).status;
        assert_eq!(v(stopped("")), Pass);
        assert_eq!(v(stopped(" program_rc=0")), Fail);
        assert_eq!(v(stopped(" ran=1")), Fail);
    }

    #[test]
    fn the_setup_row_fails_on_anything_but_one_whole_line() {
        let sid = "sid=S-1-15-2-1-2-3-4-5-6-7";
        let step = |out: &[&str], err: &[&str]| {
            vec![("contained", StepOut { rc: Some(0), out: s(out), err: s(err), file: FileState::NotLaunched })]
        };
        let good = format!("SBRUN setup ok profile=1 removed_folder=0 removed_key=0 {sid}");
        assert_eq!(status("setup", step(&[&good], &[])), Pass);
        let no_profile = format!("SBRUN setup ok profile=0 removed_folder=0 removed_key=0 {sid}");
        assert_eq!(verdict("setup", step(&[&no_profile], &[])).got, "ok/no_profile");
        assert_eq!(verdict("setup", step(&[&format!("{good} left_out=job")], &[])).got, "ok/left_out");
        assert_eq!(verdict("setup", step(&[&good, &good], &[])).got, "badline");
        assert_eq!(verdict("setup", step(&[&good], &["x"])).got, "badline");
        assert_eq!(status("setup", step(&[], &[])), Fail);
    }

    #[test]
    fn the_java_rows_fail_and_lack_a_control_as_the_containment_rows_do() {
        let sb = "SBRUN rc=0 cause=exit seconds=3.0 peak_mb=300 left=0";
        let j = |line: &str| launched(sb, FileState::Lines(s(&[line])));
        let ctl = |line: &str| StepOut { rc: Some(0), out: s(&[line]), err: Vec::new(), file: FileState::NotLaunched };
        // JNotok
        let resolve = |c: &str, k: &str| jstatus("net.resolve", vec![("contained", j(c)), ("control", ctl(k))]);
        let answered = "JPROBE resolve ok - n=2";
        assert_eq!(resolve("JPROBE resolve error java.net.UnknownHostException", answered), Pass);
        assert_eq!(resolve(answered, answered), Fail);
        assert_eq!(resolve("JPROBE resolve usage -", answered), Fail);
        assert_eq!(resolve("JPROBE resolve error java.net.UnknownHostException", "JPROBE resolve error x"), NoControl);
        // JRefused with the contained try succeeding
        let read = vec![("contained", j("JPROBE read ok - n=24")), ("control", ctl("JPROBE read ok - n=24"))];
        assert_eq!(jstatus("read.user_profile", read), Fail);
        // JNet with nothing heard
        let net = vec![
            ("listener", plain("PROBE listen ok 0 n=0")),
            ("contained", j("JPROBE connect error java.net.SocketException")),
            ("control", ctl("JPROBE connect error java.net.ConnectException")),
        ];
        assert_eq!(jstatus("net.connect", net), NoControl);
    }

    #[test]
    fn the_udp_loopback_row_without_a_control() {
        let parts = vec![
            ("listener", plain("PROBE listen ok 0 n=0")),
            ("contained", ran("PROBE udp ok 0")),
            ("control", plain("PROBE udp error 10051")),
        ];
        assert_eq!(status("net.loopback_udp", parts), NoControl);
    }

    #[test]
    fn hello_fails_on_an_old_runtime_a_preparation_not_ready_or_no_run() {
        let sb = "SBRUN rc=0 cause=exit seconds=3.0 peak_mb=300 left=0";
        let s01 = r"@work@\run\j\s01";
        let probe = |java: &str, tmp: &str| format!("JPROBE hello ok - java={java} tmp={tmp} home={s01}\\home");
        let hello = |lines: Vec<String>| vec![("contained", launched(sb, FileState::Lines(lines)))];
        let prep = |prober: &str| {
            vec![format!("JHOST prober {prober}"), "JHOST winsock ok".into(), "JHOST iftable ok".into()]
        };
        let good = [prep("ok"), vec![probe("1.8.0_471", &format!(r"{s01}\tmp"))]].concat();
        assert_eq!(jstatus("hello", hello(good.clone())), Pass);
        let tmp = format!(r"{s01}\tmp");
        assert_eq!(jstatus("hello", hello([prep("ok"), vec![probe("11.0.2", &tmp)]].concat())), Fail);
        assert_eq!(jstatus("hello", hello([prep("error 5"), vec![probe("1.8.0_471", &tmp)]].concat())), Fail);
        assert_eq!(jstatus("hello", hello(good[1..].to_vec())), Fail, "no prober line");
        let twice = [vec!["JHOST prober ok".to_string()], good.clone()].concat();
        assert_eq!(verdict_in(Table::Java, "hello", hello(twice), Vec::new()).got, "badline");
        let climbing = [prep("ok"), vec![probe("1.8.0_471", &format!(r"{s01}\..\..\tmp"))]].concat();
        assert_eq!(jstatus("hello", hello(climbing)), Fail);
        let refused = "SBRUN rc=70 cause=setup call=check_job error=0 seconds=0.0 peak_mb=0 left=0";
        let not_run = vec![("contained", launched(refused, FileState::Lines(good)))];
        assert_eq!(jstatus("hello", not_run), Fail);
    }

    #[test]
    fn the_own_station_row_wants_a_clean_end_and_exactly_its_two_fields() {
        let good = "PROBE ownsta ok 0 granted=0x00020123 other=0";
        let by = |sb: &str, line: &str| {
            verdict("winsta.own_rights", vec![("contained", launched(sb, FileState::Lines(s(&[line]))))])
        };
        assert_eq!(by(EXIT, good).status, Pass);
        let v = by("SBRUN rc=71 cause=time seconds=40.0 peak_mb=3 left=0", good);
        assert_eq!((v.got.as_str(), v.status), ("ok/granted=0x00020123/other=0/rc=71/time", Fail));
        assert_eq!(by("SBRUN rc=4 cause=exit seconds=1.0 peak_mb=3 left=0", good).status, Fail);
        assert_eq!(by("SBRUN rc=0 cause=time seconds=1.0 peak_mb=3 left=0", good).status, Fail);
        for odd in [
            "PROBE ownsta ok 5 granted=0x00020123 other=0",
            "PROBE ownsta ok 0x00000000 granted=0x00020123 other=0",
            "PROBE ownsta ok 0 n=1 granted=0x00020123 other=0",
            "PROBE ownsta ok 0 granted=0x00020123 other=0 more=1",
        ] {
            let v = by(EXIT, odd);
            assert_eq!((v.got.as_str(), v.status), ("ok/granted=0x00020123/other=0/odd", Fail), "{odd}");
        }
        for twice in ["granted=0x00020123 granted=0x00020123 other=0", "granted=0x00020123 other=0 other=0"] {
            let v = by(EXIT, &format!("PROBE ownsta ok 0 {twice}"));
            assert_eq!((v.got.as_str(), v.status), ("badline", Fail), "{twice}");
        }
    }

    #[test]
    fn a_launch_that_ran_without_a_station_word_fails_every_mode() {
        let held = Station::Held { opened: false, before: 4, after: Some(4) };
        for (mode, own) in [(Station::New, "new"), (Station::Joined, "joined"), (held, "joined")] {
            assert_eq!(station_ok(&stationed(Some(mode), &[own, own])), Some(true), "{mode:?}");
            assert_eq!(station_ok(&stationed(Some(mode), &[own, "-", "-"])), Some(false), "{mode:?}");
            assert_eq!(station_ok(&stationed(Some(mode), &[own, "foo"])), Some(false), "{mode:?}");
        }
        let with = |line: &str| beside_a_good_one("info.hosts", &[line]);
        for cause in RAN {
            let line = format!("SBRUN rc=0 cause={cause} seconds=1.0 peak_mb=3 left=0");
            assert_eq!(with(&line), ((1, 0, 1), Some(false)), "{cause}");
            // the test build that makes no station, in its own row alone, and no other test build
            let left_out = format!("{line} left_out=station");
            assert_eq!(beside_a_good_one("left_out.station", &[&left_out]), ((1, 0, 0), Some(true)), "{cause}");
            assert_eq!(with(&left_out), ((1, 0, 1), Some(false)), "{cause}");
            let other = format!("{line} left_out=job");
            assert_eq!(beside_a_good_one("left_out.station", &[&other]), ((1, 0, 1), Some(false)), "{cause}");
        }
        for early in [
            "rc=64 cause=refused reason=outside",
            "rc=65 cause=folders reason=space",
            "rc=70 cause=setup call=busy error=32",
        ] {
            let line = format!("SBRUN {early} seconds=0.0 peak_mb=0 left=0");
            assert_eq!(with(&line), ((1, 0, 0), Some(true)), "{early}");
            assert_eq!(with(&format!("{line} station=foo")), ((1, 0, 1), Some(false)), "{early}");
            // the launcher's own statement that the program ran outweighs the cause
            for ran in ["ran=1", "program_rc=0", "program_rc=0 ran=1"] {
                assert_eq!(with(&format!("{line} {ran}")), ((1, 0, 1), Some(false)), "{early} {ran}");
            }
        }
    }

    /// The counts, and mode `new`'s verdict, of a launch that made its station and of row `id` with these output lines.
    fn beside_a_good_one(id: &str, lines: &[&str]) -> ((usize, usize, usize), Option<bool>) {
        let mut r = stationed(Some(Station::New), &["new"]);
        let step = StepOut { rc: None, out: s(lines), err: Vec::new(), file: FileState::Absent };
        r.rows.push((id.into(), RowOut::Ran(vec![("contained".into(), step)])));
        (station_counts(&r), station_ok(&r))
    }

    #[test]
    fn a_launchers_line_that_cannot_be_read_as_an_early_end_counts_as_a_launch_without_a_word() {
        let counted = ((1, 0, 1), Some(false));
        // a report row, where nothing else would fail
        let revoke =
            "SBRUN rc=70 cause=setup call=x error=5 seconds=1.0 peak_mb=3 left=0 program_rc=0 ran=1 revoke=failed";
        assert_eq!(beside_a_good_one("info.hosts", &[revoke]), counted);
        // a cause nobody knows
        assert_eq!(beside_a_good_one("info.hosts", &["SBRUN rc=0 cause=other seconds=1.0 peak_mb=3 left=0"]), counted);
        // starts as the launcher's and is not whole, in whatever row; one step counts once
        let busy = "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0";
        for lines in [&["SBRUN rc=0"][..], &["SBRUN rc=70 cause="], &["SBRUN"], &[busy, busy], &["x", busy]] {
            assert_eq!(beside_a_good_one("info.hosts", lines), counted, "{lines:?}");
        }
        assert_eq!(beside_a_good_one("left_out.station", &["SBRUN rc= cause=exit left_out=station"]), counted);
        // no launcher's line at all: nothing can be read from it
        for lines in [&[][..], &["x"], &["a SBRUN rc=0 cause=exit"]] {
            assert_eq!(beside_a_good_one("info.hosts", lines), ((1, 0, 0), Some(true)), "{lines:?}");
        }
    }

    #[test]
    fn a_program_may_read_its_own_station_and_neither_change_nor_delete_it() {
        let own = |line: &str| {
            let v = verdict("winsta.own_rights", vec![("contained", ran(line))]);
            assert_eq!((v.want, v.control.as_str()), ("unowned", "none"));
            (v.got, v.status)
        };
        let ok = |granted: &str, other: &str| own(&format!("PROBE ownsta ok 0 granted={granted} other={other}"));
        assert_eq!(ok("0x00020123", "0"), ("ok/granted=0x00020123/other=0".into(), Pass));
        assert_eq!(ok("0x00000002", "0").1, Pass);
        // every right, as the launcher once gave them
        assert_eq!(ok("0x000F016F", "0"), ("ok/granted=0x000F016F/other=0".into(), Fail));
        for one in ["0x00030123", "0x00060123", "0x000a0123"] {
            assert_eq!(ok(one, "0").1, Fail, "{one}");
        }
        // a program that may not even read its station's attributes shows only that the tries do not work
        assert_eq!(ok("0x00000000", "0").1, Fail);
        assert_eq!(ok("0x00020121", "0").1, Fail);
        assert_eq!(ok("0x00020123", "6"), ("ok/granted=0x00020123/other=6".into(), Fail));
        // a line that is not whole
        for bad in ["20123", "0x20123", "0x0002012g", "0x+0020123", ""] {
            assert_eq!(ok(bad, "0").1, Fail, "{bad:?}");
        }
        assert_eq!(own("PROBE ownsta ok 0"), ("ok/granted=-/other=-/odd".into(), Fail));
        assert_eq!(own("PROBE ownsta ok 0 granted=0x00020123").1, Fail);
        assert_eq!(own("PROBE ownsta error 6 q=station"), ("error/6".into(), Fail));
        assert_eq!(own("PROBE ownsta refused 5").1, Fail);
        assert_eq!(status("winsta.own_rights", Vec::new()), Fail);
    }

    /// A raw output whose launched steps ended with these station words (`-` for a line without one).
    fn stationed(station: Option<Station>, words: &[&str]) -> Raw {
        let line = |w: &&str| if *w == "-" { EXIT.to_string() } else { format!("{EXIT} station={w}") };
        let parts = words.iter().map(|w| ("contained", launched(&line(w), FileState::Lines(Vec::new())))).collect();
        Raw { station, ..raw(Table::Containment, vec![("x", parts)]) }
    }

    #[test]
    fn the_launchers_station_words_are_counted_over_every_launched_step() {
        let mut r = stationed(None, &["new", "joined", "-", "new"]);
        assert_eq!(station_counts(&r), (2, 1, 1));
        // another row's, of a launch that ended early; an uncontained program's line does not count, and a broken
        // one is a launch that names no station, whatever word it holds
        let setup = "SBRUN rc=70 cause=setup call=check_lpac error=5 seconds=0.0 peak_mb=0 left=0 station=joined";
        let word = format!("{EXIT} station=new");
        let broken = StepOut { out: s(&[&word, &word]), ..launched(&word, FileState::Absent) };
        let parts = [launched(setup, FileState::Absent), plain(&word), broken];
        r.rows.push(("y".into(), RowOut::Ran(parts.into_iter().map(|p| ("contained".to_string(), p)).collect())));
        r.rows.push(("z".into(), RowOut::Skipped(s(&["desktop"]))));
        assert_eq!(station_counts(&r), (2, 2, 2));
        assert_eq!(station_ok(&r), None, "no mode, no rule");
    }

    #[test]
    fn each_station_mode_wants_its_own_word_and_never_the_other() {
        let held = |opened, before, after| Station::Held { opened, before, after };
        let ok = |station: Station, words: &[&str]| station_ok(&stationed(Some(station), words));
        assert_eq!(ok(Station::New, &["new", "new"]), Some(true));
        assert_eq!(ok(Station::New, &["new", "joined"]), Some(false));
        for joined in [Station::Joined, held(false, 4, Some(6)), held(true, 4, Some(4))] {
            assert_eq!(ok(joined, &["joined", "joined"]), Some(true), "{joined:?}");
            assert_eq!(ok(joined, &["joined", "new"]), Some(false), "{joined:?}");
        }
        for any in [Station::New, Station::Joined, held(false, 4, Some(4))] {
            assert_eq!(ok(any, &["-"]), Some(false), "no line with a word: {any:?}");
            assert_eq!(ok(any, &[]), Some(false), "no line at all: {any:?}");
        }
    }

    #[test]
    fn a_held_stations_list_grows_by_two_entries_at_most() {
        let ok = |opened, before, after| {
            station_ok(&stationed(Some(Station::Held { opened, before, after }), &["joined"]))
        };
        assert_eq!(ok(false, 4, Some(4)), Some(true));
        assert_eq!(ok(false, 4, Some(6)), Some(true));
        assert_eq!(ok(false, 4, Some(7)), Some(false));
        assert_eq!(ok(false, 4, Some(3)), Some(false), "an entry was taken off");
        // another program's station: what else it admits meanwhile is not the launcher's
        assert_eq!(ok(true, 4, Some(9)), Some(true));
        // the count at the end is missing: the run was cut short, or the list could not be read
        assert_eq!(ok(false, 4, None), Some(false));
        assert_eq!(ok(true, 4, None), Some(false));
    }

    #[test]
    fn the_last_line_ends_with_the_stations() {
        let tail = |station, words: &[&str]| station_tail(&stationed(station, words));
        let held = |opened, after| Some(Station::Held { opened, before: 4, after });
        assert_eq!(tail(None, &["new", "joined", "-"]), " station_new=1 station_joined=1 station_none=1");
        assert_eq!(tail(Some(Station::New), &["new"]), " station_new=1 station_joined=0 station_none=0 station=new:ok");
        assert_eq!(
            tail(Some(Station::New), &["joined"]),
            " station_new=0 station_joined=1 station_none=0 station=new:fail"
        );
        assert_eq!(
            tail(Some(Station::Joined), &["joined"]),
            " station_new=0 station_joined=1 station_none=0 station=joined:ok"
        );
        assert_eq!(
            tail(held(false, Some(6)), &["joined"]),
            " station_new=0 station_joined=1 station_none=0 station=held:ok hold=new hold_added=2"
        );
        assert_eq!(
            tail(held(false, Some(7)), &["joined"]),
            " station_new=0 station_joined=1 station_none=0 station=held:fail hold=new hold_added=3"
        );
        assert_eq!(
            tail(held(true, Some(4)), &["new"]),
            " station_new=1 station_joined=0 station_none=0 station=held:fail hold=opened hold_added=0"
        );
        assert_eq!(
            tail(held(true, None), &["joined"]),
            " station_new=0 station_joined=1 station_none=0 station=held:fail hold=opened hold_added=none"
        );
    }

    #[test]
    fn a_screen_answer_without_its_count_is_not_whole() {
        let parts = vec![("contained", ran("PROBE screen ok 0")), ("control", plain("PROBE screen ok 0 n=40"))];
        let v = verdict("screen", parts);
        assert_eq!((v.got.as_str(), v.status), ("badline", Fail));
    }

    #[test]
    fn a_skip_for_a_row_that_cannot_lack_anything_or_a_part_twice_or_unknown_fails() {
        let mut r = raw(Table::Containment, Vec::new());
        r.rows.push(("setup.unraised".into(), RowOut::Skipped(vec!["x".into()])));
        let v = judge_all(&rows::all(), &r).into_iter().find(|v| v.id == "setup.unraised").unwrap();
        assert_eq!((v.got.as_str(), v.status), ("badskip", Fail));
        let twice = vec![("contained", ran("PROBE read ok 0")), ("contained", ran("PROBE read ok 0"))];
        assert_eq!(verdict("read.own_disc", twice).got, "badline");
        let unknown = vec![("contained", ran("PROBE read ok 0")), ("stranger", ran("PROBE read ok 0"))];
        assert_eq!(verdict("read.own_disc", unknown).got, "badline");
    }

    #[test]
    fn the_exit_rule_with_and_without_require_all() {
        let v = |id: &str, status: Status| {
            Verdict { id: id.into(), want: "x", got: "x".into(), control: "x".into(), status }
        };
        let (none, listed) = (Skips::default(), may(&["net.gateway"]));
        let all = Skips::RequireAll;
        let fine = vec![v("a", Pass), v("info.x", Report), v("clip", NoControl), v("net.smb_pipe", NoControl)];
        assert_eq!(exit_code(&fine, &none, false), 0);
        assert_eq!(exit_code(&fine, &all, false), 0);
        assert_eq!(exit_code(&fine, &all, true), 1);
        assert_eq!(exit_code(&fine, &none, true), 0);
        let skipped = [fine.clone(), vec![v("net.gateway", Status::Skip)]].concat();
        assert_eq!(exit_code(&skipped, &listed, false), 0);
        assert_eq!(exit_code(&skipped, &none, false), 1);
        assert_eq!(exit_code(&skipped, &all, false), 1);
        assert_eq!(exit_code(&[fine.clone(), vec![v("b", Fail)]].concat(), &none, false), 1);
        assert_eq!(exit_code(&[fine, vec![v("windows", NoControl)]].concat(), &none, false), 1);
        let line = table_line(&[v("a", Pass), v("b", Status::Skip)], true);
        assert_eq!(line, "TABLE pass=1 fail=0 nocontrol=0 report=0 skip=1 rows=2 elevated=1");
    }

    #[test]
    fn the_row_line() {
        let v = Verdict { id: "token".into(), want: "token", got: "ok".into(), control: "none".into(), status: Pass };
        assert_eq!(v.line(), "ROW token want=token got=ok control=none PASS");
    }

    #[test]
    fn the_peak_is_the_largest_contained_peak() {
        let mb = |m: u64| format!("SBRUN rc=0 cause=exit seconds=1.0 peak_mb={m} left=0");
        let r = raw(
            Table::Java,
            vec![
                ("gc", vec![("contained", launched(&mb(280), FileState::Absent))]),
                ("image", vec![("contained", launched(&mb(304), FileState::Absent))]),
            ],
        );
        assert_eq!(peak(&crate::java_rows::all(), &r), Some((304, "image".into())));
    }
}
