//! The conductor: makes the work folder's layout, runs each row's steps (the launcher with the probe or the Java host
//! inside it, and the uncontained controls), records what they printed in `raw.txt`, removes what it made, and judges
//! the table from `raw.txt` read back, so that `judge` on a kept `raw.txt` gives the same lines.
//!
//! # `raw.txt`
//!
//! One record a line, split on `\n` only (a `\r` before it is dropped); every private value already replaced by its
//! `@key@`. The first three lines, the fourth when the run was given `--station`, then one block per row in the order
//! the rows ran:
//!
//! ```text
//! RAW containment|java 1
//! ELEVATED 0|1|none                   the table's own token was raised (none: it could not be read, which every rule
//!                                     but the folder rows' takes as raised; files from before 2026-12-28 say 1 then)
//! COMMIT <MiB>|none                   the system's free commit, asked before the first row
//! STATION new|joined|held             the run's `--station`; `held` is followed by ` hold=new|opened entries=<n>`:
//!                                     whether the station was made or was there, and its access list's entries then
//! ROW <id>
//! SKIP <word> ...                     the row did not run: the keys and things it lacked
//! STEP <part> rc=<n>|none file=notlaunched|absent|present|lines
//! CMD <command line>                  what was started (not read back)
//! OUT <line>                          one line of the step's standard output (`OUT ` and nothing for an empty one)
//! ERR <line>                          one line of its standard error
//! FILE <line>                         one line of its session's stdout.txt, when file=lines
//! NOTE <text>                         anything else worth keeping (not read back)
//! HELD entries=<n>|none               `held` only, after the last row: the list's entries then (none: not read)
//! END                                 the table ended
//! ```
//!
//! `rc=none`: the step did not start or was ended at its limit. `file=`: `notlaunched` for a step that is not a
//! contained run; `absent` or `present` when the launcher's line says the program did not run (the file is not read);
//! `lines` when it did (`exit`, `time`, `write`, `memory`) and the `FILE` lines follow (none for a missing or empty
//! file). A row with no `STEP` and no `SKIP` ran nothing of its own (`setup.unraised`). A file without the `STATION`
//! line (a run without the option, or one from before there was one) is judged with no rule on the stations. A file
//! with it must have its `END` too: without it the run did not finish, `judge` prints `UNFINISHED no end record` before
//! the last line and exits 1. A run that reads its own file back asks for the `END` whatever its mode: it always writes
//! one, so a file without it was not written whole.
//!
//! # The work folder
//!
//! The table starts only when `WORK\disc` and `WORK\run` are each empty or absent and `WORK\outside` and
//! `WORK\kept.txt` are absent; otherwise it stops with a usage line before anything runs. It makes the layout the rows
//! name, and at the end removes only what it made: the folders below `disc` and `run` it made, `outside`, `kept.txt`,
//! and `disc` and `run` themselves when it made them and they are empty again. It never removes the work folder, its
//! `launch.lock`, or anything outside it but the second work folder. A junction is removed as a junction first.
//!
//! The containment table also makes the second work folder, `@work_second@`, beside the work folder: `disc\a\a.txt`
//! and `run\s1`, all a launch checks before its locks. It refuses to start when anything of that name is there, and
//! removes the whole folder at the end, with the `launch.lock` the launcher left in it.
//!
//! # Timing
//!
//! A row's groups run one after the other. In a group of more than one step, the steps with no delay start first, in
//! the background; each other step starts its delay in seconds after the step before it ended (the first, after the
//! background steps started), and the group ends when all have ended. Every step is ended at its own limit, and a
//! started program is ended when the conductor lets go of it for any reason, so no probe is left running.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::judge::{self, answer_line, sbrun, FileState, Mode, Raw, RowOut, Skips, Station, StepOut, Table, RAN};
use crate::rows::{self, Need, Row, Step, COMMIT_MARGIN, COMMIT_MIN_A, LONG_FOLDER};
use crate::table::{values, Redactor, Run, Values};
#[cfg(windows)]
use crate::win::station::Held;

// ---------------------------------------------------------------------------------------------------------------
// raw.txt

/// The header lines.
pub(crate) fn header(table: Table, elevated: Option<bool>, commit: Option<u64>, station: Option<&Station>) -> String {
    let mut s = format!(
        "RAW {} 1\nELEVATED {}\nCOMMIT {}\n",
        table.word(),
        elevated.map_or("none".to_string(), |e| u8::from(e).to_string()),
        commit.map_or("none".to_string(), |c| c.to_string())
    );
    if let Some(station) = station {
        s.push_str(&format!("STATION {}", station.mode().word()));
        if let Station::Held { opened, before, .. } = station {
            s.push_str(&format!(" hold={} entries={before}", if *opened { "opened" } else { "new" }));
        }
        s.push('\n');
    }
    s
}

/// The held station's line after the last row.
pub(crate) fn held_line(after: Option<u32>) -> String {
    format!("HELD entries={}\n", after.map_or("none".to_string(), |n| n.to_string()))
}

/// What follows `STATION ` in the header; None when it is not of the format.
fn station_of(text: &str) -> Option<Station> {
    let toks: Vec<&str> = text.split(' ').collect();
    match toks.as_slice() {
        ["new"] => Some(Station::New),
        ["joined"] => Some(Station::Joined),
        ["held", hold, entries] => {
            let opened = match *hold {
                "hold=new" => false,
                "hold=opened" => true,
                _ => return None,
            };
            let before = entries.strip_prefix("entries=")?.parse::<u32>().ok()?;
            Some(Station::Held { opened, before, after: None })
        }
        _ => None,
    }
}

/// One row's block (its notes after the steps).
pub(crate) fn block(id: &str, row: &RowOut, cmds: &[String], notes: &[String]) -> String {
    let mut s = format!("ROW {id}\n");
    match row {
        RowOut::Skipped(words) => s.push_str(&format!("SKIP {}\n", words.join(" "))),
        RowOut::Ran(parts) => {
            for (i, (part, out)) in parts.iter().enumerate() {
                let rc = out.rc.map_or("none".to_string(), |r| r.to_string());
                let file = match out.file {
                    FileState::NotLaunched => "notlaunched",
                    FileState::Absent => "absent",
                    FileState::Present => "present",
                    FileState::Lines(_) => "lines",
                };
                s.push_str(&format!("STEP {part} rc={rc} file={file}\n"));
                if let Some(c) = cmds.get(i) {
                    s.push_str(&format!("CMD {c}\n"));
                }
                for l in &out.out {
                    s.push_str(&format!("OUT {l}\n"));
                }
                for l in &out.err {
                    s.push_str(&format!("ERR {l}\n"));
                }
                if let FileState::Lines(lines) = &out.file {
                    for l in lines {
                        s.push_str(&format!("FILE {l}\n"));
                    }
                }
            }
        }
    }
    for n in notes {
        s.push_str(&format!("NOTE {n}\n"));
    }
    s
}

/// Reads `raw.txt` back. Err holds the number of the first line not of the format.
pub(crate) fn parse(text: &str) -> Result<Raw, usize> {
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).enumerate();
    let mut next = || lines.next().map(|(i, l)| (i + 1, l));
    let table = match next() {
        Some((_, "RAW containment 1")) => Table::Containment,
        Some((_, "RAW java 1")) => Table::Java,
        Some((n, _)) => return Err(n),
        None => return Err(1),
    };
    let elevated = match next() {
        Some((_, "ELEVATED 0")) => Some(false),
        Some((_, "ELEVATED 1")) => Some(true),
        Some((_, "ELEVATED none")) => None,
        Some((n, _)) => return Err(n),
        None => return Err(2),
    };
    let commit_free = match next() {
        Some((_, "COMMIT none")) => None,
        Some((n, l)) => match l.strip_prefix("COMMIT ").and_then(|c| c.parse::<u64>().ok()) {
            Some(c) => Some(c),
            None => return Err(n),
        },
        None => return Err(3),
    };
    let mut raw = Raw { table, elevated, commit_free, station: None, ended: false, rows: Vec::new() };
    // `HELD` was read: no row follows it
    let mut let_go = false;
    while let Some((n, line)) = next() {
        if line.is_empty() {
            continue;
        }
        if raw.ended {
            return Err(n);
        }
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "STATION" if n == 4 => raw.station = Some(station_of(rest).ok_or(n)?),
            "HELD" if !let_go => {
                let Some(Station::Held { after, .. }) = &mut raw.station else {
                    return Err(n);
                };
                *after = match rest.strip_prefix("entries=") {
                    Some("none") => None,
                    Some(v) => Some(v.parse::<u32>().map_err(|_| n)?),
                    None => return Err(n),
                };
                let_go = true;
            }
            "ROW" if !rest.is_empty() && !rest.contains(' ') && !let_go => {
                raw.rows.push((rest.to_string(), RowOut::Ran(Vec::new())));
            }
            "SKIP" => match raw.rows.last_mut() {
                Some((_, row)) if matches!(&*row, RowOut::Ran(p) if p.is_empty()) => {
                    *row = RowOut::Skipped(rest.split(' ').filter(|w| !w.is_empty()).map(String::from).collect());
                }
                _ => return Err(n),
            },
            "STEP" => {
                let Some((_, RowOut::Ran(parts))) = raw.rows.last_mut() else {
                    return Err(n);
                };
                let toks: Vec<&str> = rest.split(' ').collect();
                let [part, rc, file] = toks.as_slice() else {
                    return Err(n);
                };
                let rc = match rc.strip_prefix("rc=") {
                    Some("none") => None,
                    Some(v) => Some(v.parse::<i64>().map_err(|_| n)?),
                    None => return Err(n),
                };
                let file = match file.strip_prefix("file=") {
                    Some("notlaunched") => FileState::NotLaunched,
                    Some("absent") => FileState::Absent,
                    Some("present") => FileState::Present,
                    Some("lines") => FileState::Lines(Vec::new()),
                    _ => return Err(n),
                };
                if part.is_empty() {
                    return Err(n);
                }
                parts.push((part.to_string(), StepOut { rc, out: Vec::new(), err: Vec::new(), file }));
            }
            "OUT" | "ERR" | "FILE" => {
                let Some((_, RowOut::Ran(parts))) = raw.rows.last_mut() else {
                    return Err(n);
                };
                let Some((_, step)) = parts.last_mut() else {
                    return Err(n);
                };
                if !line.contains(' ') {
                    return Err(n);
                }
                let text = rest.to_string();
                match (word, &mut step.file) {
                    ("OUT", _) => step.out.push(text),
                    ("ERR", _) => step.err.push(text),
                    (_, FileState::Lines(l)) => l.push(text),
                    _ => return Err(n),
                }
            }
            "CMD" | "NOTE" => {}
            "END" if rest.is_empty() => raw.ended = true,
            _ => return Err(n),
        }
    }
    Ok(raw)
}

/// Judges `raw`, prints the rows' lines (and the Java table's peak) and the last line to `out` and to `table_txt`,
/// and gives the exit code. `fresh`: the run itself reads back what it wrote, so the end record must be there whatever
/// the mode.
fn report(raw: &Raw, skips: &Skips, out: &mut dyn Write, table_txt: Option<&Path>, fresh: bool) -> i32 {
    let rows = raw.table.rows();
    let verdicts = judge::judge_all(&rows, raw);
    let mut text = String::new();
    for v in &verdicts {
        text.push_str(&v.line());
        text.push('\n');
    }
    if raw.table == Table::Java {
        match judge::peak(&rows, raw) {
            Some((mb, row)) => text.push_str(&format!("PEAK mb={mb} row={row}\n")),
            None => text.push_str("PEAK mb=none row=none\n"),
        }
    }
    let unfinished = (fresh || raw.station.is_some()) && !raw.ended;
    if unfinished {
        text.push_str("UNFINISHED no end record\n");
    }
    text.push_str(&judge::table_line(&verdicts, raw.taken_as_raised()));
    text.push_str(&judge::station_tail(raw));
    text.push('\n');
    let _ = out.write_all(text.as_bytes());
    if let Some(p) = table_txt {
        if fs::write(p, &text).is_err() {
            let _ = writeln!(out, "lazymkv-menu-table: table.txt could not be written");
            return 1;
        }
    }
    // stations that do not fit the run's mode, or a run that did not finish, end as a failed row does
    if unfinished || judge::station_ok(raw) == Some(false) {
        return 1;
    }
    judge::exit_code(&verdicts, skips, raw.taken_as_raised())
}

/// `judge containment|java RAW_FILE`: the same lines a run printed, from its kept `raw.txt`, with the same choice of
/// the rows that may skip.
pub(crate) fn judge_file(table: Table, path: &Path, skips: &Skips, out: &mut dyn Write) -> i32 {
    let Ok(bytes) = fs::read(path) else {
        let _ = writeln!(out, "lazymkv-menu-table: the raw file cannot be read");
        return 2;
    };
    match parse(&String::from_utf8_lossy(&bytes)) {
        Ok(raw) if raw.table == table => report(&raw, skips, out, None, false),
        Ok(_) => {
            let _ = writeln!(out, "lazymkv-menu-table: the raw file is of the other table");
            2
        }
        Err(n) => {
            let _ = writeln!(out, "lazymkv-menu-table: the raw file is not well formed at line {n}");
            2
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Starting programs

/// A started program, ended and waited for when it is let go.
struct Guard(Option<Child>);

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// A step ready to start, every placeholder filled in.
#[derive(Clone, Debug)]
struct Ready {
    part: &'static str,
    exe: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
    session: Option<PathBuf>,
    launched: bool,
    delay: u32,
    timeout: u32,
}

/// What a step left, before redaction.
struct Done {
    out: StepOut,
    cmd: String,
    notes: Vec<String>,
}

/// Bytes to lines: a last `\n` ends the last line; each line loses one `\r` at its end.
pub(crate) fn lines(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    if text.is_empty() {
        return Vec::new();
    }
    let text = text.strip_suffix('\n').unwrap_or(&text);
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect()
}

fn command_line(exe: &str, args: &[String]) -> String {
    let quote = |a: &str| if a.is_empty() || a.contains(' ') { format!("\"{a}\"") } else { a.to_string() };
    std::iter::once(quote(exe)).chain(args.iter().map(|a| quote(a))).collect::<Vec<_>>().join(" ")
}

/// Starts `r` in `cwd`, waits for it up to its limit, and for a contained run reads its session's `stdout.txt` when
/// the launcher's line says the program ran.
fn execute(r: &Ready, cwd: &Path) -> Done {
    let mut notes = Vec::new();
    let cmd = command_line(&r.exe, &r.args);
    let stdout_txt = r.session.as_ref().map(|s| s.join("stdout.txt"));
    // an old stdout.txt that stays is never read as this launch's answer
    let mut stale = false;
    if let Some(f) = &stdout_txt {
        if fs::symlink_metadata(f).is_ok_and(|m| m.is_file()) && fs::remove_file(f).is_err() {
            notes.push(format!("{}: an old stdout.txt could not be removed, so it is not read", r.part));
            stale = true;
        }
    }
    let not_run = if r.launched { FileState::Absent } else { FileState::NotLaunched };
    let mut c = Command::new(&r.exe);
    c.args(&r.args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    for (k, v) in &r.env {
        c.env(k, v);
    }
    let mut child = match c.spawn() {
        Ok(child) => child,
        Err(e) => {
            notes.push(format!("{}: not started, error {}", r.part, e.raw_os_error().unwrap_or(-1)));
            return Done { out: StepOut { rc: None, out: Vec::new(), err: Vec::new(), file: not_run }, cmd, notes };
        }
    };
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        let (tx, rx) = mpsc::channel();
        if let Some(mut p) = pipe {
            thread::spawn(move || {
                let mut v = Vec::new();
                let _ = p.read_to_end(&mut v);
                let _ = tx.send(v);
            });
        }
        rx
    };
    let out_rx = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err_rx = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let mut guard = Guard(Some(child));
    let start = Instant::now();
    let limit = Duration::from_secs(u64::from(r.timeout));
    let rc = loop {
        let Some(child) = guard.0.as_mut() else { break None };
        match child.try_wait() {
            Ok(Some(status)) => break status.code().map(i64::from),
            Ok(None) if start.elapsed() >= limit => {
                notes.push(format!("{}: ended at its limit of {} s", r.part, r.timeout));
                if let Some(mut c) = guard.0.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                break None;
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => break None,
        }
    };
    drop(guard);
    let mut take = |rx: mpsc::Receiver<Vec<u8>>, name: &str| match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(v) => lines(&v),
        Err(_) => {
            notes.push(format!("{}: its {name} stayed open", r.part));
            Vec::new()
        }
    };
    let out = take(out_rx, "standard output");
    let err = take(err_rx, "standard error");
    let file = match &stdout_txt {
        None => FileState::NotLaunched,
        Some(f) => {
            let cause = sbrun(&out, &err).ok().and_then(|sb| sb.get("cause").cloned());
            let ran = cause.is_some_and(|c| RAN.contains(&c.as_str()));
            if ran && !stale {
                FileState::Lines(fs::read(f).map(|b| lines(&b)).unwrap_or_default())
            } else if fs::symlink_metadata(f).is_ok() {
                FileState::Present
            } else {
                FileState::Absent
            }
        }
    };
    Done { out: StepOut { rc, out, err, file }, cmd, notes }
}

/// Runs one group as the module's head says; the outputs in the group's own order.
fn run_group(group: &[Ready], cwd: &Path) -> Vec<Done> {
    if group.len() == 1 {
        return vec![execute(&group[0], cwd)];
    }
    let mut done: Vec<Option<Done>> = group.iter().map(|_| None).collect();
    thread::scope(|scope| {
        let background: Vec<_> = group
            .iter()
            .enumerate()
            .filter(|(_, r)| r.delay == 0)
            .map(|(i, r)| (i, scope.spawn(move || execute(r, cwd))))
            .collect();
        let mut mark = Instant::now();
        for (i, r) in group.iter().enumerate().filter(|(_, r)| r.delay > 0) {
            let due = mark + Duration::from_secs(u64::from(r.delay));
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                thread::sleep(wait);
            }
            done[i] = Some(execute(r, cwd));
            mark = Instant::now();
        }
        for (i, h) in background {
            done[i] = Some(h.join().unwrap_or_else(|_| Done {
                out: StepOut { rc: None, out: Vec::new(), err: Vec::new(), file: FileState::NotLaunched },
                cmd: String::new(),
                notes: vec!["a step's thread stopped".into()],
            }));
        }
    });
    done.into_iter().flatten().collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Windows' answers

#[cfg(windows)]
fn elevated() -> Option<bool> {
    crate::win::table::elevated()
}

#[cfg(not(windows))]
fn elevated() -> Option<bool> {
    None
}

#[cfg(windows)]
fn short_path(path: &str) -> Option<String> {
    crate::win::table::short_path(path)
}

#[cfg(not(windows))]
fn short_path(_path: &str) -> Option<String> {
    None
}

#[cfg(windows)]
fn short_last_part(path: &str) -> Option<String> {
    crate::win::table::short_last_part(path)
}

#[cfg(not(windows))]
fn short_last_part(_path: &str) -> Option<String> {
    None
}

#[cfg(windows)]
fn cd_drive() -> bool {
    crate::win::table::cd_drive()
}

#[cfg(not(windows))]
fn cd_drive() -> bool {
    false
}

#[cfg(windows)]
fn user_key(key: &str) -> bool {
    crate::win::table::user_key(key)
}

#[cfg(not(windows))]
fn user_key(_key: &str) -> bool {
    false
}

/// Elsewhere there is no window station to hold.
#[cfg(not(windows))]
enum Held {}

#[cfg(not(windows))]
impl Held {
    fn hold() -> Result<Held, (&'static str, u32)> {
        Err(("CreateWindowStationW", 0))
    }

    fn opened(&self) -> bool {
        match *self {}
    }

    fn entries(&self) -> Result<u32, (&'static str, u32)> {
        match *self {}
    }
}

/// Holds the station when the run asks for it, to be let go after the last launch, and counts its list's entries. Err
/// holds the usage line's words.
fn hold_for(mode: Option<Mode>) -> Result<Option<(Held, u32)>, String> {
    if mode != Some(Mode::Held) {
        return Ok(None);
    }
    Held::hold()
        .and_then(|held| held.entries().map(|n| Some((held, n))))
        .map_err(|(call, e)| format!("the window station could not be held: {call} error {e}"))
}

// ---------------------------------------------------------------------------------------------------------------
// The layout

/// What the layout holds, relative to the work folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Dir(String),
    File(String, &'static str),
    /// A junction and the folder it leads to.
    Junction(String, String),
}

/// The layout a table's rows name (the head of `rows.rs` and of `java_rows.rs`).
pub(crate) fn layout(table: Table) -> Vec<Item> {
    let d = |p: &str| Item::Dir(p.to_string());
    let f = |p: &str, text: &'static str| Item::File(p.to_string(), text);
    match table {
        Table::Containment => {
            let mut v = vec![
                d(r"disc\a"),
                f(r"disc\a\a.txt", "a\n"),
                d(r"disc\b"),
                f(r"disc\b\b.txt", "b\n"),
                Item::Junction(r"disc\j".into(), r"disc\a".into()),
                d(r"disc\sp ace"),
                f(r"disc\sp ace\sp.txt", "sp\n"),
                d(r"run\a\s1"),
                f(r"run\a\s1\rel.txt", "rel\n"),
                d(r"run\a\s0"),
                f(r"run\a\s0\x.txt", "x\n"),
                d(r"run\b\s1"),
                f(r"run\b\s1\x.txt", "x\n"),
                d(r"run\a\longfoldername1"),
                d(r"run\p"),
            ];
            v.extend((1..=rows::FRESH).map(|i| Item::Dir(format!(r"run\r\s{i:02}"))));
            v.push(f("kept.txt", "kept\n"));
            v
        }
        Table::Java => vec![
            d(r"disc\j"),
            f(r"disc\j\a.txt", "a\n"),
            d(r"run\j"),
            d("outside"),
            f(r"outside\jvm-outside.txt", "outside\n"),
        ],
    }
}

/// The things the end removes, in order: junctions first, then the top folders below `disc` and `run`, `outside`
/// and `kept.txt`.
pub(crate) fn removals(items: &[Item]) -> Vec<String> {
    let mut out = Vec::new();
    for it in items {
        if let Item::Junction(p, _) = it {
            out.push(p.clone());
        }
    }
    for it in items {
        let top = match it {
            Item::Dir(p) | Item::File(p, _) | Item::Junction(p, _) => {
                let mut parts = p.split('\\');
                match (parts.next(), parts.next()) {
                    (Some(first @ ("disc" | "run")), Some(second)) => format!(r"{first}\{second}"),
                    (Some(first), _) => first.to_string(),
                    _ => continue,
                }
            }
        };
        if !out.contains(&top) {
            out.push(top);
        }
    }
    out
}

/// The largest file the table copies out of a session.
const FETCH_LIMIT: u64 = 16 * 1024 * 1024;

/// A reparse point (a junction, a link or any other) on Windows.
#[cfg(windows)]
fn reparse(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn reparse(_m: &fs::Metadata) -> bool {
    false
}

/// A plain file: not a link and no reparse point.
fn plain_file(m: &fs::Metadata) -> bool {
    m.file_type().is_file() && !m.file_type().is_symlink() && !reparse(m)
}

/// What stands at `p`, never following a link: Ok(false) nothing, Ok(true) a real folder (not a link, no reparse
/// point), Err anything else.
pub(crate) fn real_folder(p: &Path) -> Result<bool, ()> {
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(()),
        Ok(m) if m.file_type().is_dir() && !m.file_type().is_symlink() && !reparse(&m) => Ok(true),
        Ok(_) => Err(()),
    }
}

/// Absent, or a real folder that is empty.
fn empty_or_absent(p: &Path) -> bool {
    match real_folder(p) {
        Ok(false) => true,
        Ok(true) => fs::read_dir(p).is_ok_and(|mut d| d.next().is_none()),
        Err(()) => false,
    }
}

/// The start rule (the module's head): the work folder a real folder; `disc` and `run` absent or real empty
/// folders; `outside` and `kept.txt` absent, and the second work folder too, when the table has one. Err holds the
/// usage line's words.
pub(crate) fn start_rule(work: &Path, second: Option<&Path>) -> Result<(), &'static str> {
    if real_folder(work) != Ok(true) {
        return Err("the work folder is not there or is a link");
    }
    if !empty_or_absent(&work.join("disc")) || !empty_or_absent(&work.join("run")) {
        return Err("the work folder's disc and run folders must each be empty or absent, and not links");
    }
    if fs::symlink_metadata(work.join("outside")).is_ok() || fs::symlink_metadata(work.join("kept.txt")).is_ok() {
        return Err("the work folder must not hold outside or kept.txt");
    }
    if second.is_some_and(|p| fs::symlink_metadata(p).is_ok()) {
        return Err("the second work folder (the work folder's name and -second, beside it) must not be there");
    }
    Ok(())
}

/// The output folder is not `disc`, `run` or `outside` of the work folder, nor the second work folder, nor inside one
/// of them.
pub(crate) fn out_allowed(out_dir: &str, work: &str, second: Option<&str>) -> bool {
    !["disc", "run", "outside"].iter().any(|name| within(out_dir, &format!(r"{work}\{name}")))
        && !second.is_some_and(|p| within(out_dir, p))
}

/// Adds each private path's 8.3 short form to the values, as the same key, when Windows gives one that differs.
fn add_short_forms(v: &mut Values) {
    for (key, value) in v.private() {
        if let Some(short) = short_path(&value).filter(|s| !s.eq_ignore_ascii_case(&value)) {
            v.alias(&key, short);
        }
    }
}

/// `path` is the work folder or below it (ASCII case ignored, as Windows compares).
fn within(path: &str, work: &str) -> bool {
    let w = format!("{work}\\");
    let below = path.len() > w.len() && path.as_bytes()[..w.len()].eq_ignore_ascii_case(w.as_bytes());
    below || path.eq_ignore_ascii_case(work)
}

struct Made {
    work: PathBuf,
    items: Vec<Item>,
    disc: bool,
    run: bool,
    /// The second work folder, once the table has made it.
    second: Option<PathBuf>,
}

/// Makes the second work folder and what a launch checks in it before its locks. The folder itself is made new: one
/// that is there is not the table's, and is neither used nor removed.
fn make_second(path: &Path, made: &mut Made) -> std::io::Result<()> {
    fs::create_dir(path)?;
    made.second = Some(path.to_path_buf());
    let disc = path.join("disc").join("a");
    fs::create_dir_all(&disc)?;
    fs::write(disc.join("a.txt"), "a\n")?;
    fs::create_dir_all(path.join("run").join("s1"))
}

/// Makes the layout; Err when a part of it could not be made (what was made is in the result's notes and removed).
fn make_layout(
    work: &Path,
    second: Option<&Path>,
    items: Vec<Item>,
    system: Option<&str>,
    notes: &mut Vec<String>,
) -> Result<Made, Made> {
    let (disc, run) = (!work.join("disc").exists(), !work.join("run").exists());
    let mut made = Made { work: work.to_path_buf(), items: Vec::new(), disc, run, second: None };
    if second.is_some_and(|p| make_second(p, &mut made).is_err()) {
        notes.push("the second work folder could not be made".into());
        return Err(made);
    }
    for it in items {
        let ok = match &it {
            Item::Dir(p) => fs::create_dir_all(work.join(p)).is_ok(),
            Item::File(p, text) => fs::write(work.join(p), text).is_ok(),
            Item::Junction(p, target) => {
                let _ = fs::create_dir_all(work.join("disc"));
                match system {
                    Some(sys) => {
                        let r = Ready {
                            part: "junction",
                            exe: format!(r"{sys}\System32\cmd.exe"),
                            args: ["/c", "mklink", "/J"]
                                .iter()
                                .map(|s| s.to_string())
                                .chain([work.join(p), work.join(target)].iter().map(|x| x.display().to_string()))
                                .collect(),
                            env: Vec::new(),
                            session: None,
                            launched: false,
                            delay: 0,
                            timeout: 30,
                        };
                        let done = execute(&r, work);
                        if done.out.rc != Some(0) {
                            notes.push("the junction could not be made; its row is skipped".into());
                        }
                        // a junction not made is not a failure of the layout: its row needs it and is skipped
                        true
                    }
                    None => {
                        notes.push("no SystemRoot: the junction was not made".into());
                        true
                    }
                }
            }
        };
        made.items.push(it);
        if !ok {
            notes.push("a part of the layout could not be made".into());
            return Err(made);
        }
    }
    Ok(made)
}

/// Removes what `made` made (the module's head says what).
fn remove_layout(made: &Made, notes: &mut Vec<String>) {
    let work = &made.work;
    for rel in removals(&made.items) {
        let p = work.join(&rel);
        let Ok(meta) = fs::symlink_metadata(&p) else { continue };
        let is_junction = made.items.iter().any(|i| matches!(i, Item::Junction(j, _) if *j == rel));
        let gone = if is_junction {
            fs::remove_dir(&p).is_ok() || !p.exists()
        } else if meta.is_dir() {
            fs::remove_dir_all(&p).is_ok()
        } else {
            fs::remove_file(&p).is_ok()
        };
        if !gone {
            notes.push(format!("left in the work folder: {rel}"));
        }
    }
    for (name, made_it) in [("disc", made.disc), ("run", made.run)] {
        let p = work.join(name);
        if made_it && p.exists() && fs::remove_dir(&p).is_err() {
            notes.push(format!("left in the work folder: {name} (not empty)"));
        }
    }
    if let Some(p) = &made.second {
        if fs::remove_dir_all(p).is_err() && fs::symlink_metadata(p).is_ok() {
            notes.push("left beside the work folder: the second work folder".into());
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The run

fn usage(out: &mut dyn Write, why: &str) -> i32 {
    let _ = writeln!(out, "lazymkv-menu-table: {why}");
    2
}

/// The values of a run: its paths, the environment and the values file.
fn run_values(run: &Run, out_dir: Option<&str>) -> Result<Values, String> {
    let mut paths: Vec<(&str, &str)> = vec![
        ("launcher", run.launcher.as_str()),
        ("programs", run.programs.as_str()),
        ("work", run.work.as_str()),
        ("java_home", run.java_home.as_str()),
    ];
    if let Some(t) = &run.test_builds {
        paths.push(("test_builds", t));
    }
    if let Some(o) = out_dir {
        paths.push(("out", o));
    }
    let file = match &run.values {
        Some(f) => Some(fs::read(f).map_err(|_| "the values file cannot be read".to_string())?),
        None => None,
    };
    let text = file.map(|b| String::from_utf8(b).map_err(|_| "the values file is not UTF-8".to_string())).transpose()?;
    let env = |k: &str| std::env::var(k).ok();
    values(&paths, &env, text.as_deref()).map_err(|e| e.trim_start_matches("lazymkv-menu-table: ").to_string())
}

/// What a row lacks to run: the keys without a value and the needs not met.
fn lacks(row: &Row, v: &Values) -> Vec<String> {
    let mut words: Vec<String> = row.keys().into_iter().filter(|k| v.get(k).is_none()).collect();
    for n in &row.needs {
        let word = match n {
            Need::Desktop => (!v.desktop).then_some("desktop"),
            Need::CdDrive => (!cd_drive()).then_some("cd_drive"),
            Need::Folder(p) => (!v.fill(p).is_some_and(|p| Path::new(&p).is_dir())).then_some("folder"),
            Need::File(p) => (!v.fill(p).is_some_and(|p| Path::new(&p).is_file())).then_some("file"),
            Need::Unraised => v.raised.then_some("unraised"),
            Need::UserKey(k) => (!user_key(k)).then_some("user_key"),
        };
        if let Some(w) = word {
            if !words.iter().any(|x| x == w) {
                words.push(w.to_string());
            }
        }
    }
    words
}

/// A step with its placeholders filled in (None when a key has no value: the row was checked before).
fn ready(s: &Step, v: &Values) -> Option<Ready> {
    let path = std::env::var("PATH").unwrap_or_default();
    Some(Ready {
        part: s.part,
        exe: v.fill(&s.exe)?,
        args: s.args.iter().map(|a| v.fill(a)).collect::<Option<_>>()?,
        env: s
            .env
            .iter()
            .map(|(k, val)| v.fill(val).map(|f| (k.to_string(), f.replace("%PATH%", &path))))
            .collect::<Option<_>>()?,
        session: match &s.session {
            Some(p) => Some(PathBuf::from(v.fill(p)?)),
            None => None,
        },
        launched: s.launched,
        delay: s.delay,
        timeout: s.timeout,
    })
}

fn redacted(o: StepOut, r: &Redactor) -> StepOut {
    let all = |v: Vec<String>| v.into_iter().map(|l| r.redact(&l)).collect::<Vec<_>>();
    let file = match o.file {
        FileState::Lines(l) => FileState::Lines(all(l)),
        other => other,
    };
    StepOut { rc: o.rc, out: all(o.out), err: all(o.err), file }
}

/// Runs one row; its block for `raw.txt`.
fn run_row(row: &Row, v: &Values, red: &Redactor, out_dir: &Path) -> String {
    let lacking = lacks(row, v);
    if !lacking.is_empty() {
        return block(row.id, &RowOut::Skipped(lacking), &[], &[]);
    }
    // every step is filled in before the first one starts: a row is skipped whole or runs whole
    let filled = row.groups.iter().map(|g| g.iter().map(|s| ready(s, v)).collect::<Option<Vec<_>>>());
    let Some(groups) = filled.collect::<Option<Vec<_>>>() else {
        return block(row.id, &RowOut::Skipped(vec!["value".into()]), &[], &[]);
    };
    let work = PathBuf::from(v.get("work").unwrap_or_default());
    let mut parts = Vec::new();
    let mut cmds = Vec::new();
    let mut notes = Vec::new();
    for ready_group in &groups {
        for (r, done) in ready_group.iter().zip(run_group(ready_group, &work)) {
            parts.push((r.part.to_string(), redacted(done.out, red)));
            cmds.push(red.redact(&done.cmd));
            notes.extend(done.notes.iter().map(|n| red.redact(n)));
        }
    }
    let work_text = v.get("work").unwrap_or_default();
    for (p, dir) in row.cleanup_dirs.iter().map(|p| (p, true)).chain(row.cleanup_files.iter().map(|p| (p, false))) {
        let Some(path) = v.fill(p) else { continue };
        if !within(&path, work_text) || path.eq_ignore_ascii_case(work_text) {
            notes.push(format!("not removed, outside the work folder: {p}"));
            continue;
        }
        let pb = PathBuf::from(&path);
        if fs::symlink_metadata(&pb).is_err() {
            continue;
        }
        let gone = if dir { fs::remove_dir_all(&pb).is_ok() } else { fs::remove_file(&pb).is_ok() };
        if !gone {
            notes.push(format!("could not be removed: {p}"));
        }
    }
    if let Some(f) = row.fetch.as_ref().and_then(|f| v.fill(f)) {
        let src = PathBuf::from(&f);
        // the contained program wrote it: copied only as a plain file of a bounded size, never through a link
        match (src.file_name(), fs::symlink_metadata(&src)) {
            (Some(name), Ok(m)) if plain_file(&m) && m.len() <= FETCH_LIMIT => {
                if fs::copy(&src, out_dir.join(name)).is_err() {
                    notes.push("the row's file could not be copied to the output folder".into());
                }
            }
            (_, Ok(_)) => notes.push("the row's file is not a plain file of at most 16 MiB: not copied".into()),
            _ => notes.push("the row's file is not there".into()),
        }
    }
    block(row.id, &RowOut::Ran(parts), &cmds, &notes)
}

/// The free commit in MiB by the uncontained probe's `meminfo`.
fn commit_free(v: &Values) -> Option<u64> {
    let r = ready(&rows::probe("meminfo", &["meminfo"]), v)?;
    let done = execute(&Ready { timeout: 30, ..r }, Path::new(v.get("work")?));
    match done.out.out.as_slice() {
        [one] => {
            let line = answer_line(one, "PROBE", "meminfo").filter(|l| l.status == "ok");
            line.and_then(|l| l.n).map(|n| n.max(0) as u64)
        }
        _ => None,
    }
}

/// `containment` and `java`: the whole table.
pub(crate) fn table(run: &Run, out: &mut dyn Write) -> i32 {
    let Some(table) = run.table else { return usage(out, "no table") };
    let out_dir = run.out.clone().unwrap_or_default();
    let mut v = match run_values(run, Some(&out_dir)) {
        Ok(v) => v,
        Err(why) => return usage(out, &why),
    };
    let work = PathBuf::from(&run.work);
    let second = v.get("work_second").filter(|_| table == Table::Containment).map(str::to_string);
    let second_path = second.as_ref().map(PathBuf::from);
    if let Err(why) = start_rule(&work, second_path.as_deref()) {
        return usage(out, why);
    }
    if !out_allowed(&out_dir, &run.work, second.as_deref()) {
        let why = "the output folder is inside the work folder's disc, run or outside folder or the second work folder";
        return usage(out, why);
    }
    // before anything is made or launched; every way out of this function lets go of it
    let held = match hold_for(run.station) {
        Ok(h) => h,
        Err(why) => return usage(out, &why),
    };
    let station = run.station.map(|mode| match (&held, mode) {
        (Some((h, before)), _) => Station::Held { opened: h.opened(), before: *before, after: None },
        (None, Mode::New) => Station::New,
        (None, _) => Station::Joined,
    });
    let out_path = PathBuf::from(&out_dir);
    if fs::create_dir_all(&out_path).is_err() {
        return usage(out, "the output folder cannot be made");
    }
    add_short_forms(&mut v);
    let raw_path = out_path.join("raw.txt");
    let Ok(mut raw_file) = fs::File::create(&raw_path) else {
        return usage(out, "raw.txt cannot be written");
    };
    let mut notes = Vec::new();
    let elevated = elevated();
    if elevated.is_none() {
        notes.push("the token's elevation could not be read: taken as raised, but not by the folder rows".to_string());
    }
    v.raised = elevated != Some(false);
    let commit = if table == Table::Containment { commit_free(&v) } else { None };
    if let Some(a) = commit.filter(|a| *a >= COMMIT_MIN_A) {
        v.set("commit_floor", (a - COMMIT_MARGIN).to_string());
    }
    let red = v.redactor();
    let mut write = |text: &str| {
        let _ = raw_file.write_all(text.as_bytes());
        let _ = raw_file.flush();
    };
    write(&header(table, elevated, commit, station.as_ref()));
    let made = match make_layout(&work, second_path.as_deref(), layout(table), v.get("system"), &mut notes) {
        Ok(m) => m,
        Err(m) => {
            remove_layout(&m, &mut notes);
            write(&notes.iter().map(|n| format!("NOTE {}\n", red.redact(n))).collect::<String>());
            let _ = writeln!(out, "lazymkv-menu-table: the work folder's layout could not be made");
            return 1;
        }
    };
    if table == Table::Containment {
        if let Some(long) = v.fill(LONG_FOLDER) {
            if let Some(part) = short_last_part(&long).filter(|p| !p.eq_ignore_ascii_case("longfoldername1")) {
                v.set("short_name", format!(r"{}\run\a\{part}", run.work));
            }
        }
    }
    write(&notes.drain(..).map(|n| format!("NOTE {}\n", red.redact(&n))).collect::<String>());
    for row in table.rows() {
        write(&run_row(&row, &v, &red, &out_path));
    }
    if let Some((h, _)) = held {
        let after = h.entries();
        if let Err((call, e)) = after {
            notes.push(format!("the held station's list could not be read again: {call} error {e}"));
        }
        write(&held_line(after.ok()));
    }
    remove_layout(&made, &mut notes);
    write(&notes.iter().map(|n| format!("NOTE {}\n", red.redact(n))).collect::<String>());
    write("END\n");
    drop(raw_file);
    let raw = match fs::read(&raw_path).ok().map(|b| parse(&String::from_utf8_lossy(&b))) {
        Some(Ok(raw)) => raw,
        _ => {
            let _ = writeln!(out, "lazymkv-menu-table: raw.txt could not be read back");
            return 1;
        }
    };
    report(&raw, &run.skips, out, Some(&out_path.join("table.txt")), true)
}

/// `try`: one contained `token`; whether the containment holds on this machine at all, and which way the launch came
/// to its station.
pub(crate) fn try_once(run: &Run, out: &mut dyn Write) -> i32 {
    let mut v = match run_values(run, None) {
        Ok(v) => v,
        Err(why) => return usage(out, &why),
    };
    let work = PathBuf::from(&run.work);
    let (disc_root, run_root) = (work.join("disc"), work.join("run"));
    if real_folder(&work) != Ok(true) || real_folder(&disc_root).is_err() || real_folder(&run_root).is_err() {
        return usage(out, "the work folder, its disc and its run folder must be real folders (or absent)");
    }
    let (disc, sessions) = (disc_root.join("try"), run_root.join("try"));
    if fs::symlink_metadata(&disc).is_ok() || fs::symlink_metadata(&sessions).is_ok() {
        return usage(out, "the work folder already holds disc\\try or run\\try");
    }
    // held until the end of this function, past the one launch
    let _held = match hold_for(run.station) {
        Ok(h) => h,
        Err(why) => return usage(out, &why),
    };
    add_short_forms(&mut v);
    let red = v.redactor();
    let made_disc = !work.join("disc").exists();
    let made_run = !work.join("run").exists();
    let step = rows::launch(&["token"]).disc(r"@work@\disc\try").session(r"@work@\run\try\s1").step("contained");
    let line = match (fs::create_dir_all(&disc).and(fs::create_dir_all(&sessions)), ready(&step, &v)) {
        (Ok(()), Some(r)) => try_output(&execute(&r, &work).out, &red),
        _ => "TRY contained=no rc=none cause=folders call=none error=0 station=none".to_string(),
    };
    let _ = fs::remove_dir_all(&sessions);
    let _ = fs::remove_dir_all(&disc);
    for (name, made) in [("disc", made_disc), ("run", made_run)] {
        if made {
            let _ = fs::remove_dir(work.join(name));
        }
    }
    // the line holds only words and numbers today; it went through the redaction like every other line
    let _ = writeln!(out, "{line}");
    0
}

/// The try's line as printed: through the redaction.
pub(crate) fn try_output(o: &StepOut, red: &Redactor) -> String {
    red.redact(&verdict_of_try(o))
}

/// The try's one line; its last word is the launcher's own station word, or `none` when its line has none.
pub(crate) fn verdict_of_try(o: &StepOut) -> String {
    let sb = match sbrun(&o.out, &o.err) {
        Ok(sb) => sb,
        Err(word) => return format!("TRY contained=no rc=none cause={word} call=none error=0 station=none"),
    };
    let get = |k: &str| sb.get(k).map(String::as_str);
    let station = get("station").filter(|w| ["new", "joined"].contains(w)).unwrap_or("none");
    let token_ok = match &o.file {
        FileState::Lines(l) => match l.as_slice() {
            [one] => answer_line(one, "PROBE", "token")
                .is_some_and(|t| t.status == "ok" && t.extra.get("appcontainer").map(String::as_str) == Some("1")),
            _ => false,
        },
        _ => false,
    };
    if get("rc") == Some("0") && get("cause") == Some("exit") && token_ok {
        return format!("TRY contained=yes station={station}");
    }
    format!(
        "TRY contained=no rc={} cause={} call={} error={} station={station}",
        get("rc").unwrap_or("none"),
        get("cause").unwrap_or("none"),
        get("call").unwrap_or("none"),
        get("error").unwrap_or("0")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn out(rc: Option<i64>, lines: &[&str], file: FileState) -> StepOut {
        StepOut { rc, out: s(lines), err: Vec::new(), file }
    }

    fn sample() -> Raw {
        Raw {
            table: Table::Containment,
            elevated: Some(false),
            commit_free: Some(9000),
            station: None,
            ended: true,
            rows: vec![
                (
                    "setup".into(),
                    RowOut::Ran(vec![(
                        "contained".into(),
                        out(Some(0), &["SBRUN setup ok profile=1"], FileState::NotLaunched),
                    )]),
                ),
                ("setup.unraised".into(), RowOut::Ran(Vec::new())),
                ("space.args".into(), RowOut::Ran(vec![(
                    "contained".into(),
                    StepOut {
                        rc: Some(0),
                        out: s(&["SBRUN rc=0 cause=exit seconds=0.1 peak_mb=2 left=0"]),
                        err: s(&["", "two  spaces "]),
                        file: FileState::Lines(s(&["a b", "c\"d", "e\\", ""])),
                    },
                )])),
                ("lock.busy".into(), RowOut::Ran(vec![
                    ("first".into(), out(None, &[], FileState::Lines(Vec::new()))),
                    ("contained".into(), out(Some(70), &["SBRUN x"], FileState::Absent)),
                    ("other".into(), out(Some(-1), &[], FileState::Present)),
                ])),
                ("net.gateway".into(), RowOut::Skipped(s(&["outside_host", "desktop"]))),
            ],
        }
    }

    fn write(raw: &Raw) -> String {
        let mut text = header(raw.table, raw.elevated, raw.commit_free, raw.station.as_ref());
        for (id, row) in &raw.rows {
            let cmds = vec!["@launcher@ \"a b\"".to_string(); 3];
            text.push_str(&block(id, row, &cmds, &["a note".to_string()]));
        }
        if let Some(Station::Held { after, .. }) = raw.station {
            text.push_str(&held_line(after));
        }
        text.push_str("END\n");
        text
    }

    #[test]
    fn raw_txt_reads_back_as_it_was_written() {
        let raw = sample();
        assert_eq!(parse(&write(&raw)), Ok(raw.clone()));
        let crlf = write(&raw).replace('\n', "\r\n");
        assert_eq!(parse(&crlf), Ok(raw.clone()));
        let mut java = raw;
        java.table = Table::Java;
        java.commit_free = None;
        for (elevated, line) in [(Some(true), "ELEVATED 1"), (None, "ELEVATED none")] {
            java.elevated = elevated;
            assert_eq!(write(&java).lines().nth(1), Some(line));
            assert_eq!(parse(&write(&java)), Ok(java.clone()));
        }
    }

    #[test]
    fn raw_txt_not_of_the_format_is_refused_with_its_line() {
        let good = write(&sample());
        assert_eq!(parse(""), Err(1));
        assert_eq!(parse("RAW other 1\n"), Err(1));
        assert_eq!(parse("RAW java 1\nELEVATED 2\n"), Err(2));
        assert_eq!(parse("RAW java 1\nELEVATED 0\nCOMMIT x\n"), Err(3));
        let head = "RAW java 1\nELEVATED 0\nCOMMIT none\n";
        assert_eq!(parse(&format!("{head}OUT x\n")), Err(4));
        assert_eq!(parse(&format!("{head}ROW a\nSTEP p rc=x file=lines\n")), Err(5));
        assert_eq!(parse(&format!("{head}ROW a\nSTEP p rc=0 file=other\n")), Err(5));
        assert_eq!(parse(&format!("{head}ROW a\nSTEP p rc=0 file=absent\nFILE x\n")), Err(6));
        assert_eq!(parse(&format!("{head}ROW a\nSTEP p rc=0 file=absent\nOUT\n")), Err(6));
        assert_eq!(parse(&format!("{head}ROW a\nSTEP p rc=0 file=absent\nSKIP x\n")), Err(6));
        assert_eq!(parse(&format!("{head}ROW a\nWHAT\n")), Err(5));
        assert_eq!(parse(&format!("{head}END\nROW a\n")), Err(5));
        assert!(parse(&good.replace("END\n", "")).is_ok(), "a run cut short is still judged");
    }

    #[test]
    fn judging_a_kept_raw_txt_prints_the_rows_and_the_last_line() {
        let dir = std::env::temp_dir().join(format!("lazymkv-table-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("raw.txt");
        fs::write(&path, write(&sample())).unwrap();
        let mut out = Vec::new();
        assert_eq!(judge_file(Table::Containment, &path, &Skips::default(), &mut out), 1);
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), rows::all().len() + 1);
        assert!(lines[0].starts_with("ROW setup want=ok got=ok/no_sid "), "{}", lines[0]);
        assert!(lines.contains(&"ROW net.gateway want=blocked got=skip/outside_host,desktop control=skip SKIP"));
        assert!(lines.last().unwrap().starts_with("TABLE pass="));
        // the two launcher's lines of the sample are not whole: neither names a station
        assert!(lines.last().unwrap().ends_with(" rows=132 elevated=0 station_new=0 station_joined=0 station_none=2"));
        let mut out = Vec::new();
        assert_eq!(judge_file(Table::Java, &path, &Skips::default(), &mut out), 2);
        let mut out = Vec::new();
        assert_eq!(judge_file(Table::Java, &dir.join("none.txt"), &Skips::default(), &mut out), 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_stations_record_reads_back_and_only_where_it_belongs() {
        let held = |opened, after| Station::Held { opened, before: 4, after };
        for station in [Station::New, Station::Joined, held(false, Some(6)), held(true, Some(4)), held(true, None)] {
            let raw = Raw { station: Some(station), ..sample() };
            assert_eq!(parse(&write(&raw)), Ok(raw.clone()), "{station:?}");
            assert_eq!(parse(&write(&raw).replace('\n', "\r\n")), Ok(raw), "{station:?}");
        }
        let line = |s: Station| header(Table::Java, Some(false), None, Some(&s)).lines().nth(3).map(String::from);
        assert_eq!(line(Station::New).as_deref(), Some("STATION new"));
        assert_eq!(line(Station::Joined).as_deref(), Some("STATION joined"));
        assert_eq!(line(held(false, None)).as_deref(), Some("STATION held hold=new entries=4"));
        assert_eq!(line(held(true, None)).as_deref(), Some("STATION held hold=opened entries=4"));
        assert_eq!(held_line(Some(6)), "HELD entries=6\n");
        assert_eq!(held_line(None), "HELD entries=none\n");
        let head = "RAW java 1\nELEVATED 0\nCOMMIT none\n";
        for bad in ["", " other", " held", " held hold=x entries=4", " held hold=new entries=x", " new hold=new"] {
            assert_eq!(parse(&format!("{head}STATION{bad}\nEND\n")), Err(4), "{bad:?}");
        }
        assert_eq!(parse(&format!("{head}ROW a\nSTATION new\n")), Err(5), "not after a row");
        assert_eq!(parse(&format!("{head}STATION new\nSTATION new\n")), Err(5), "once");
        assert_eq!(parse(&format!("{head}HELD entries=4\n")), Err(4), "nothing was held");
        assert_eq!(parse(&format!("{head}STATION new\nHELD entries=4\n")), Err(5), "nothing was held");
        let head = format!("{head}STATION held hold=new entries=4\n");
        assert_eq!(parse(&format!("{head}HELD entries=x\n")), Err(5));
        assert_eq!(parse(&format!("{head}HELD entries=4\nHELD entries=4\n")), Err(6), "once");
        assert_eq!(parse(&format!("{head}HELD entries=4\nROW a\n")), Err(6), "after the last row");
        assert!(parse(&format!("{head}ROW a\nHELD entries=4\nNOTE x\nEND\n")).is_ok());
    }

    /// A containment run without one failed row, and the choice that lets it pass: a raised one that lacked everything
    /// a row can lack, whose report rows ran with these station words.
    fn unfailed(words: &[&str]) -> (Raw, Skips) {
        let line = |w: &str| format!("SBRUN rc=0 cause=exit seconds=0.1 peak_mb=2 left=0 station={w}");
        let mut words = words.iter();
        let mut rows = Vec::new();
        for r in rows::all() {
            let word = if r.kind.is_report() { words.next() } else { None };
            let row = match word {
                Some(w) => {
                    let step = out(Some(0), &[&line(w)], FileState::Lines(Vec::new()));
                    RowOut::Ran(vec![("contained".into(), step)])
                }
                None => RowOut::Skipped(s(&["unraised"])),
            };
            rows.push((r.id.to_string(), row));
        }
        let skips = Skips::May(rows.iter().map(|(id, _)| id.clone()).collect());
        (Raw { elevated: Some(true), rows, ..sample() }, skips)
    }

    /// The exit code and the text of `judge` on `text`.
    fn judged(test: &str, text: &str, skips: &Skips) -> (i32, String) {
        let path = std::env::temp_dir().join(format!("lazymkv-table-{test}-{}.txt", std::process::id()));
        fs::write(&path, text).unwrap();
        let mut out = Vec::new();
        let rc = judge_file(Table::Containment, &path, skips, &mut out);
        fs::remove_file(&path).unwrap();
        (rc, String::from_utf8(out).unwrap())
    }

    #[test]
    fn a_failed_station_rule_alone_fails_the_table() {
        for (words, mode, want) in [
            (["joined", "joined"], None, 0),
            (["joined", "joined"], Some(Station::Joined), 0),
            (["joined", "joined"], Some(Station::New), 1),
            (["new", "new"], Some(Station::New), 0),
            (["new", "joined"], Some(Station::New), 1),
        ] {
            let (raw, skips) = unfailed(&words);
            let raw = Raw { station: mode, ..raw };
            let mut out = Vec::new();
            assert_eq!(report(&raw, &skips, &mut out, None, true), want, "{words:?} {mode:?}");
            let (rc, text) = judged("rule", &write(&raw), &skips);
            assert_eq!(rc, want, "{words:?} {mode:?}");
            assert_eq!(text.as_bytes(), out);
            assert!(text.contains("\nTABLE pass=0 fail=0 "), "{text}");
        }
    }

    #[test]
    fn a_run_with_a_mode_that_did_not_reach_its_end_fails() {
        let (raw, skips) = unfailed(&["new"]);
        let cut = |raw: &Raw| write(raw).strip_suffix("END\n").unwrap().to_string();
        // without the mode's record: judged as before there was one
        assert_eq!(judged("cut-old", &write(&raw), &skips), judged("cut-old", &cut(&raw), &skips));
        assert_eq!(judged("cut-old", &cut(&raw), &skips).0, 0);
        let raw = Raw { station: Some(Station::New), ..raw };
        assert_eq!(judged("cut-new", &write(&raw), &skips).0, 0);
        let (rc, text) = judged("cut-new", &cut(&raw), &skips);
        assert_eq!(rc, 1);
        let last: Vec<&str> = text.lines().rev().take(2).collect();
        assert!(last[0].starts_with("TABLE ") && last[0].ends_with(" station=new:ok"), "{text}");
        assert_eq!(last[1], "UNFINISHED no end record");
    }

    #[test]
    fn a_kept_raw_txt_with_a_station_is_judged_as_the_run_printed_it() {
        let mut raw = sample();
        raw.station = Some(Station::Held { opened: false, before: 4, after: Some(6) });
        // without the two rows whose launcher's line is not whole: it would fail the mode
        raw.rows.retain(|(id, _)| id != "space.args" && id != "lock.busy");
        let joined = "SBRUN rc=0 cause=exit seconds=0.1 peak_mb=2 left=0 station=joined";
        raw.rows.push(("token".into(), RowOut::Ran(vec![(
            "contained".into(),
            out(Some(0), &[joined], FileState::Lines(Vec::new())),
        )])));
        let dir = std::env::temp_dir().join(format!("lazymkv-table-station-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (path, table_txt) = (dir.join("raw.txt"), dir.join("table.txt"));
        fs::write(&path, write(&raw)).unwrap();
        let (mut printed, mut judged) = (Vec::new(), Vec::new());
        let ran = report(&raw, &Skips::default(), &mut printed, Some(&table_txt), true);
        assert_eq!(judge_file(Table::Containment, &path, &Skips::default(), &mut judged), ran);
        assert_eq!(judged, printed);
        assert_eq!(fs::read(&table_txt).unwrap(), printed);
        let text = String::from_utf8(printed).unwrap();
        let tail = " station_new=0 station_joined=1 station_none=0 station=held:ok hold=new hold_added=2\n";
        assert!(text.ends_with(tail), "{text}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn a_station_that_cannot_be_held_stops_the_run_with_a_plain_line() {
        assert!(matches!(hold_for(None), Ok(None)));
        assert!(matches!(hold_for(Some(Mode::New)), Ok(None)));
        assert!(matches!(hold_for(Some(Mode::Joined)), Ok(None)));
        let why = hold_for(Some(Mode::Held)).err().unwrap();
        assert_eq!(why, "the window station could not be held: CreateWindowStationW error 0");
    }

    #[test]
    fn the_java_table_prints_its_peak_before_the_last_line() {
        let raw = Raw { table: Table::Java, commit_free: None, rows: Vec::new(), ..sample() };
        let mut out = Vec::new();
        assert_eq!(report(&raw, &Skips::default(), &mut out, None, true), 1);
        let text = String::from_utf8(out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 21 + 2);
        assert_eq!(lines[21], "PEAK mb=none row=none");
    }

    #[test]
    fn output_bytes_become_lines() {
        assert_eq!(lines(b""), Vec::<String>::new());
        assert_eq!(lines(b"one\r\n"), s(&["one"]));
        assert_eq!(lines(b"a b\nc\"d\ne\\\n\n"), s(&["a b", "c\"d", "e\\", ""]));
        assert_eq!(lines(b"no end"), s(&["no end"]));
        assert_eq!(lines(b"\n"), s(&[""]));
        assert_eq!(lines(b"caf\xe9\n"), s(&["caf\u{fffd}"]));
    }

    #[test]
    fn the_layouts_and_what_the_end_removes() {
        let c = removals(&layout(Table::Containment));
        assert_eq!(c[0], r"disc\j");
        for want in [r"disc\a", r"disc\b", r"disc\sp ace", r"run\a", r"run\b", r"run\p", r"run\r", "kept.txt"] {
            assert!(c.iter().any(|x| x == want), "{want}");
        }
        assert_eq!(c.len(), 9);
        assert_eq!(removals(&layout(Table::Java)), s(&[r"disc\j", r"run\j", "outside"]));
        // nothing the end removes is the work folder, its lock, or outside it
        for r in c.iter().chain(removals(&layout(Table::Java)).iter()) {
            assert!(!r.is_empty() && !r.contains("..") && !r.contains(':') && !r.starts_with('\\'), "{r}");
            assert!(!r.eq_ignore_ascii_case("launch.lock"));
        }
        // each fresh session folder is there for the argument rows' check
        let is_fresh = |i: &Item| matches!(i, Item::Dir(p) if p.starts_with(r"run\r\"));
        let fresh = layout(Table::Containment).into_iter().filter(is_fresh);
        assert_eq!(fresh.count(), 44);
    }

    #[test]
    fn within_the_work_folder() {
        assert!(within(r"\top\w\run\x", r"\top\w"));
        assert!(within(r"\TOP\W\run", r"\top\w"));
        assert!(within(r"\top\w", r"\top\w"));
        assert!(!within(r"\top\wx\run", r"\top\w"));
        assert!(!within(r"\", r"\top\w"));
    }

    #[cfg(windows)]
    #[test]
    fn the_users_key_is_there_only_when_it_opens() {
        assert!(user_key("Software"));
        assert!(!user_key(r"Software\lazymkv-menu-proof-no-such-key"));
    }

    #[test]
    fn a_row_lacking_a_value_or_a_thing_is_skipped_before_it_runs() {
        let v = values(&[("work", r"\top\w"), ("programs", r"\top\p")], &|_| None, None).unwrap();
        let row = rows::all().into_iter().find(|r| r.id == "net.gateway").unwrap();
        assert_eq!(lacks(&row, &v), s(&["launcher", "java_home", "outside_host", "outside_port"]));
        let clip = rows::all().into_iter().find(|r| r.id == "clip").unwrap();
        assert!(lacks(&clip, &v).contains(&"desktop".to_string()));
        let java = rows::all().into_iter().find(|r| r.id == "read.programs_java").unwrap();
        assert!(lacks(&java, &v).contains(&"folder".to_string()));
        let unraised = rows::all().into_iter().find(|r| r.id == "setup.unraised").unwrap();
        assert!(lacks(&unraised, &v).is_empty(), "not raised: it runs");
        // the user's registry key: elsewhere there is none; on Windows it depends on the user, and the word is its own
        let makemkv = rows::all().into_iter().find(|r| r.id == "reg.makemkv").unwrap();
        let keys = makemkv.keys();
        let words: Vec<String> = lacks(&makemkv, &v).into_iter().filter(|w| !keys.contains(w)).collect();
        assert!(words.is_empty() || words == s(&["user_key"]), "{words:?}");
        #[cfg(not(windows))]
        assert_eq!(words, s(&["user_key"]));
        let mut raised = v.clone();
        raised.raised = true;
        assert_eq!(lacks(&unraised, &raised), s(&["unraised"]));
        let block = run_row(&row, &v, &v.redactor(), Path::new("."));
        assert_eq!(block, "ROW net.gateway\nSKIP launcher java_home outside_host outside_port\n");
    }

    #[test]
    fn a_step_is_filled_in_and_the_controls_path_keeps_the_tables() {
        let paths =
            [("work", r"\top\w"), ("programs", r"\top\p"), ("java_home", r"\top\j"), ("launcher", r"\top\l.exe")];
        let v = values(&paths, &|_| None, None).unwrap();
        let row = crate::java_rows::all().into_iter().find(|r| r.id == "read.outside_test").unwrap();
        let c = ready(row.step("contained").unwrap(), &v).unwrap();
        assert_eq!(c.exe, r"\top\l.exe");
        assert_eq!(c.session, Some(PathBuf::from(r"\top\w\run\j\s08")));
        assert!(c.args.contains(&r"\top\p\menu-jvmhost.exe".to_string()));
        let ctl = ready(row.step("control").unwrap(), &v).unwrap();
        let path = ctl.env.iter().find(|(k, _)| k == "PATH").unwrap();
        assert!(path.1.starts_with(r"\top\j\bin;") && !path.1.contains("%PATH%"));
        assert!(ctl.env.contains(&("LIBBLURAY_CP".to_string(), r"\top\p\java\".to_string())));
    }

    #[test]
    fn the_try_line_goes_through_the_redaction() {
        let v = values(&[("work", r"\top\secret-place")], &|_| None, None).unwrap();
        let o = StepOut {
            rc: Some(70),
            out: s(&[r"SBRUN rc=70 cause=setup call=\top\secret-place error=5 seconds=0.0 peak_mb=0 left=0"]),
            err: Vec::new(),
            file: FileState::Absent,
        };
        let line = try_output(&o, &v.redactor());
        assert_eq!(line, "TRY contained=no rc=70 cause=setup call=@work@ error=5 station=none");
    }

    #[test]
    fn the_output_folder_is_not_below_disc_run_or_outside() {
        let w = r"\top\w";
        let second = Some(r"\top\w-second");
        for good in [r"\top\out", r"\top\w\out", r"\top\w-second-out"] {
            assert!(out_allowed(good, w, second), "{good}");
        }
        assert!(!out_allowed(r"\top\w-second", w, second));
        assert!(!out_allowed(r"\top\W-Second\o", w, second));
        assert!(out_allowed(r"\top\w-second\o", w, None), "a table without one");
        for bad in [r"\top\w\disc", r"\top\w\RUN\x", r"\top\w\outside\o"] {
            assert!(!out_allowed(bad, w, second), "{bad}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_start_rule_never_follows_a_link() {
        let base = std::env::temp_dir().join(format!("lazymkv-start-rule-{}", std::process::id()));
        let (work, elsewhere) = (base.join("w"), base.join("elsewhere"));
        fs::create_dir_all(&work).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        assert_eq!(start_rule(&work, None), Ok(()));
        fs::create_dir(work.join("disc")).unwrap();
        assert_eq!(start_rule(&work, None), Ok(()), "an empty real folder");
        fs::remove_dir(work.join("disc")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, work.join("disc")).unwrap();
        assert!(start_rule(&work, None).is_err(), "a link to an empty folder elsewhere");
        fs::remove_file(work.join("disc")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, work.join("outside")).unwrap();
        assert!(start_rule(&work, None).is_err(), "outside as a link");
        fs::remove_file(work.join("outside")).unwrap();
        fs::write(work.join("run"), "x").unwrap();
        assert!(start_rule(&work, None).is_err(), "run as a file");
        fs::remove_file(work.join("run")).unwrap();
        let linked = base.join("lw");
        std::os::unix::fs::symlink(&work, &linked).unwrap();
        assert!(start_rule(&linked, None).is_err(), "the work folder as a link");
        assert_eq!(real_folder(&base.join("none")), Ok(false));
        fs::remove_dir_all(&base).unwrap();
    }

    /// An empty folder of the test's own, under the user's temporary folder.
    fn scratch(test: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("lazymkv-table-{test}-{}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        base
    }

    #[test]
    fn the_second_work_folder_is_made_new_and_removed_whole() {
        let base = scratch("second");
        let (work, second) = (base.join("w"), base.join("w-second"));
        fs::create_dir(&work).unwrap();
        assert_eq!(start_rule(&work, Some(&second)), Ok(()));
        let mut notes = Vec::new();
        let made = make_layout(&work, Some(&second), Vec::new(), None, &mut notes).ok().unwrap();
        assert_eq!(fs::read_to_string(second.join("disc").join("a").join("a.txt")).unwrap(), "a\n");
        assert!(second.join("run").join("s1").is_dir());
        assert!(start_rule(&work, Some(&second)).is_err(), "left by a killed table");
        assert_eq!(start_rule(&work, None), Ok(()), "a table without one");
        // what the launcher leaves in it
        fs::write(second.join("launch.lock"), "").unwrap();
        remove_layout(&made, &mut notes);
        assert!(!second.exists() && work.is_dir());
        assert_eq!(notes, s(&[]));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_second_work_folder_the_table_did_not_make_is_never_removed() {
        let base = scratch("foreign");
        let (work, second) = (base.join("w"), base.join("w-second"));
        fs::create_dir(&work).unwrap();
        fs::create_dir(&second).unwrap();
        fs::write(second.join("theirs"), "x").unwrap();
        let mut notes = Vec::new();
        let made = make_layout(&work, Some(&second), Vec::new(), None, &mut notes).err().unwrap();
        remove_layout(&made, &mut notes);
        assert_eq!(fs::read_to_string(second.join("theirs")).unwrap(), "x");
        assert!(!second.join("disc").exists());
        assert_eq!(notes, s(&["the second work folder could not be made"]));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_layout_that_fails_still_loses_the_second_work_folder() {
        let base = scratch("half");
        let (work, second) = (base.join("w"), base.join("w-second"));
        fs::create_dir(&work).unwrap();
        // a file where no folder is: it cannot be made
        let bad = Path::new("none").join("x.txt").display().to_string();
        let mut notes = Vec::new();
        let made = make_layout(&work, Some(&second), vec![Item::File(bad, "x")], None, &mut notes).err().unwrap();
        assert!(second.is_dir());
        remove_layout(&made, &mut notes);
        assert!(!second.exists());
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_fresh_run_without_its_end_record_fails_whatever_its_mode() {
        for (station, kept) in [(None, 0), (Some(Station::New), 1)] {
            let (raw, skips) = unfailed(&["new"]);
            let raw = Raw { station, ..raw };
            let text = write(&raw);
            let by = |text: &str, fresh: bool| {
                let mut out = Vec::new();
                let rc = report(&parse(text).unwrap(), &skips, &mut out, None, fresh);
                (rc, String::from_utf8(out).unwrap().contains("\nUNFINISHED no end record\nTABLE "))
            };
            assert_eq!(by(&text, true), (0, false));
            let cut = text.strip_suffix("END\n").unwrap();
            assert_eq!(by(cut, true), (1, true));
            assert_eq!(by(cut, false), (kept, kept == 1), "judged from a kept file");
        }
    }

    #[test]
    fn the_try_line() {
        let ran = |sb: &str, file: &[&str]| StepOut {
            rc: Some(0),
            out: s(&[sb]),
            err: Vec::new(),
            file: FileState::Lines(s(file)),
        };
        let ok = "SBRUN rc=0 cause=exit seconds=0.2 peak_mb=2 left=0";
        let token = "PROBE token ok 0 appcontainer=1 lpac=1 integrity=low capabilities=0 privileges=1 admin=0";
        assert_eq!(verdict_of_try(&ran(ok, &[token])), "TRY contained=yes station=none");
        for word in ["new", "joined"] {
            let sb = format!("{ok} station={word}");
            assert_eq!(verdict_of_try(&ran(&sb, &[token])), format!("TRY contained=yes station={word}"));
        }
        let late = StepOut {
            rc: Some(70),
            out: s(&["SBRUN rc=70 cause=setup call=check_job error=0 seconds=0.0 peak_mb=0 left=0 station=joined"]),
            err: Vec::new(),
            file: FileState::Absent,
        };
        let want = "TRY contained=no rc=70 cause=setup call=check_job error=0 station=joined";
        assert_eq!(verdict_of_try(&late), want);
        assert_eq!(
            verdict_of_try(&ran(ok, &[&token.replace("appcontainer=1", "appcontainer=0")])),
            "TRY contained=no rc=0 cause=exit call=none error=0 station=none"
        );
        let setup = StepOut {
            rc: Some(70),
            out: s(&["SBRUN rc=70 cause=setup call=check_lpac error=5 seconds=0.0 peak_mb=0 left=0"]),
            err: Vec::new(),
            file: FileState::Absent,
        };
        assert_eq!(verdict_of_try(&setup), "TRY contained=no rc=70 cause=setup call=check_lpac error=5 station=none");
        let none = StepOut { rc: None, out: Vec::new(), err: Vec::new(), file: FileState::Absent };
        assert_eq!(verdict_of_try(&none), "TRY contained=no rc=none cause=noline call=none error=0 station=none");
    }
}
