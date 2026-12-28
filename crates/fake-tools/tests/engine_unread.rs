//! Whole TV jobs on stand-ins whose disc has titles that cannot be read (PU-5 in spec 16.1; rulings PU5-R1 to R14 of
//! docs/superpowers/plans/2026-12-27-unreadable-title.md), and the stand-ins themselves.

mod common;

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use common::WAIT;
use lazymkv_core::job::{FailureClass, State};
use lazymkv_engine::testkit::{ci_factor, patient_limits, retry_busy, Harness};
use lazymkv_tools::Limits;
use serde_json::{json, Value};

/// The season's first disc, which the harness builds from `tv-mapped-season`'s `disc.json`.
const DISC: &str = "movie-direct";
/// The season's second disc, a synthetic one that `tv` gives its own TheDiscDB answer.
const SECOND: &str = "standin-second";
/// The titles both discs' plans want, in plan order: episode 1, episodes 2 and 3, and episode 4 of the first disc.
const KEYS: [&str; 3] = ["t00-00801", "t01-00802", "t02-00803"];

/// The harness's own limits with `change` made.
fn limits(change: impl FnOnce(&mut Limits)) -> Limits {
    let mut limits = patient_limits();
    change(&mut limits);
    limits
}

/// A harness with a Shows folder over the mapped season, its second disc and drive, and `tv-unreadable`, started again
/// with the harness's limits after `change`. No disc is in yet. `DISC` is the season's first disc and `SECOND` the
/// second. The drive listing always holds both drives: `tok0` is `disc:0` and `tok1` is `disc:1`. Every title reads
/// well until `spoil`.
fn tv(change: impl FnOnce(&mut Limits)) -> Harness {
    let scenarios = [DISC, "tv-mapped-season", "tv-mapped-season-d2", "tv-unreadable"];
    let h = Harness::with_shows(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &scenarios, json!({}));
    h.set_limits(limits(change));
    h.restart();
    let body = fs::read_to_string(h.tools().join("thediscdb-season-d2.json")).unwrap();
    h.answer_disc(SECOND, &body);
    h
}

/// How the rip of a title that cannot be read goes. Each leaves a partial file, there before the first line, so a
/// killed run leaves one too.
#[derive(Clone, Copy)]
enum Bad {
    /// MakeMKV gives the title up by itself after 24 read errors at one offset, as the one recorded failure did (spec
    /// 10.2), and the run ends at once with exit code 1.
    Fails,
    /// `NEVER` read errors, 100 ms before each: a run of 20 s that makes no progress, so a limit that must end it is at
    /// most 4 s.
    Never,
    /// Three lines, then nothing until the run is killed.
    Silent,
}

/// The read errors of a `Bad::Never` rip.
const NEVER: usize = 200;

/// Makes the `disc:0` rips of `titles` go bad in `tools`, the folder `h.tools()` gives. It always starts from the
/// answers of `tv-mapped-season-d2`, so it undoes every earlier change of `makemkvcon64.json`: a title it does not name
/// reads well, and an empty list restores them all. The `disc:1` answers stay good. It takes the folder and not the
/// harness, so an `on_spawn` action can own a copy of the path and call it; that spawn then gets the new answer.
fn spoil(tools: &Path, titles: &[(&str, Bad)]) {
    let scenarios = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios");
    let good = fs::read(scenarios.join("tv-mapped-season-d2/makemkvcon64.json")).unwrap();
    let mut scenario: Value = serde_json::from_slice(&good).unwrap();
    let responses = scenario["responses"].as_array_mut().unwrap();
    for (key, bad) in titles {
        let needles = json!(["mkv", "disc:0", key]);
        let rip = responses.iter_mut().find(|response| response["args_contain"] == needles);
        let rip = rip.unwrap_or_else(|| panic!("no disc:0 rip of {key}"));
        let t = key.split('-').next().unwrap();
        let text = format!("rip-unread-{t}.txt");
        let mut answer =
            json!({"args_contain": needles, "stdout": text, "exit_code": 1, "creates_first": rip["creates"]});
        match bad {
            Bad::Fails => {}
            Bad::Never => {
                let recorded = fs::read_to_string(tools.join(&text)).unwrap();
                let is_error = |line: &&str| line.starts_with("MSG:2003,");
                let first = recorded.lines().position(|line| is_error(&line)).unwrap();
                let error = recorded.lines().find(is_error).unwrap();
                let mut lines: Vec<&str> = recorded.lines().filter(|line| !is_error(line)).collect();
                lines.splice(first..first, [error; NEVER]);
                let text = format!("rip-never-{t}.txt");
                put(&tools.join(&text), (lines.join("\n") + "\n").as_bytes());
                answer["stdout"] = json!(text);
                answer["pauses"] = (first..first + NEVER).map(|line| json!({"after_line": line, "ms": 100})).collect();
            }
            Bad::Silent => answer["hang_after_line"] = json!(3),
        }
        *rip = answer;
    }
    put(&tools.join("makemkvcon64.json"), &serde_json::to_vec(&scenario).unwrap());
}

/// Writes `bytes` to a file beside `path` that is then renamed over it. The engine may be running, and a stand-in that
/// reads the file meanwhile gets the old one or the new one, never half of one (as `change_responses` does).
fn put(path: &Path, bytes: &[u8]) {
    let partial = path.with_extension("partial");
    fs::write(&partial, bytes).unwrap();
    fs::rename(&partial, path).unwrap();
}

/// The title key of every rip asked of makemkvcon, in order: the name of its last argument, the title folder
/// `<staging>/<job>/rip/<key>`. It counts the rips of both drives and of both discs, whose keys are the same.
fn rips(h: &Harness) -> Vec<String> {
    let rips = h.spawns().into_iter().filter(|spawn| spawn.args.iter().any(|arg| arg == "mkv"));
    rips.map(|spawn| Path::new(spawn.args.last().unwrap()).file_name().unwrap().to_str().unwrap().to_string()).collect()
}

/// The first job of `disc`, in any drive.
fn job_of(h: &Harness, disc: &str) -> String {
    format!("{}-1", h.fingerprint(disc).to_ascii_lowercase())
}

/// Inserts `disc` in `drive`, waits until its job is Filed or Failed, and settles: the job's ID. It is for a disc's
/// first insertion only: a job that has ended before is in such a state already, and the wait would return at once.
fn run_job(h: &Harness, drive: &str, disc: &str) -> String {
    h.insert(drive, disc);
    let id = job_of(h, disc);
    h.wait("the job ends", |h| ["Filed", "Failed"].contains(&h.state_of(&id).as_str()));
    h.settle();
    id
}

/// The engine takes the shape of the recorded failure (spec 10.2) for a failed read. Until one unreadable title stops
/// nothing but itself (PU5-R1), it fails the job at once and no other title is ripped.
#[test]
fn the_stand_ins_fail_as_the_recorded_disc_did() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[0], Bad::Fails)]);
    let id = run_job(&h, "tok0", DISC);
    let failed = State::Failed { class: FailureClass::MediaReadError, from: Box::new(State::Ripping) };
    assert_eq!(h.record(&id).state, failed);
    assert_eq!(rips(&h), [KEYS[0]]);
}

// The stand-ins run by hand, as later tests rely on them, and without the engine, whose rules for such a title change.

/// The stand-in makemkvcon run by hand with the arguments of a rip from `disc:0`, killed when dropped.
struct ByHand {
    child: Child,
    /// Each line it printed, without its line end; closed once it has ended.
    lines: Receiver<String>,
    /// The title folder it was given.
    folder: PathBuf,
}

impl ByHand {
    fn rip(h: &Harness, key: &str) -> ByHand {
        let folder = h.tools().join("by-hand").join(key);
        let program = h.tools().join(format!("makemkvcon64{}", std::env::consts::EXE_SUFFIX));
        let start = || {
            let mut command = Command::new(&program);
            command.args(["mkv", "disc:0", "0"]).arg(&folder).stdin(Stdio::null()).stdout(Stdio::piped()).spawn()
        };
        let mut child = retry_busy(start).unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        ByHand { child, lines, folder }
    }

    /// The next line, or None once the run has ended.
    fn line(&self) -> Option<String> {
        match self.lines.recv_timeout(WAIT * ci_factor()) {
            Ok(line) => Some(line),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => panic!("no line from the stand-in"),
        }
    }

    fn running(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }

    /// The names in the title folder.
    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.folder).unwrap();
        entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect()
    }
}

impl Drop for ByHand {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `Bad::Fails` for each title: the title's own playlist and number, which the index guard reads (spec 6.2 step 6),
/// then a quarter of the title, 24 read errors at one offset and MakeMKV's failure, exit code 1 and a partial file.
#[test]
fn each_title_that_fails_has_its_own_playlist_and_the_recorded_shape() {
    let h = tv(|_| {});
    spoil(h.tools(), &KEYS.map(|key| (key, Bad::Fails)));
    for (n, key) in KEYS.iter().enumerate() {
        let mut run = ByHand::rip(&h, key);
        let lines: Vec<String> = std::iter::from_fn(|| run.line()).collect();
        assert_eq!(run.child.wait().unwrap().code(), Some(1), "{key}");
        let playlist = key.split('-').nth(1).unwrap();
        assert!(lines[1].ends_with(&format!(r#","{playlist}.mpls","{n}""#)), "{}", lines[1]);
        assert_eq!(lines[3], "PRGV:0,16384,65536");
        assert_eq!(lines.iter().filter(|line| **line == lines[4]).count(), 24, "{key}");
        let mut shape: Vec<&str> = lines.iter().map(|line| line.split([',', ':']).nth(1).unwrap()).collect();
        shape.dedup();
        let recorded = ["1005", "3307", "5015", "0", "2003", "5003", "2023", "5004", "5037"];
        assert_eq!(shape, recorded, "{key}");
        assert_eq!(run.files(), [format!("title_t0{n}.mkv")]);
    }
}

/// `Bad::Never` prints read errors 100 ms apart and is still running where `Bad::Fails` has ended, so a limit on read
/// errors without progress has a run to end (PU5-R13).
#[test]
fn a_title_that_never_stops_failing_goes_on_printing_read_errors() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[1], Bad::Never)]);
    let started = Instant::now();
    let mut run = ByHand::rip(&h, KEYS[1]);
    let head: Vec<String> = (0..4).map(|_| run.line().unwrap()).collect();
    assert_eq!(head[3], "PRGV:0,16384,65536");
    for _ in 0..25 {
        let line = run.line().unwrap();
        assert!(line.starts_with("MSG:2003,"), "{line}");
    }
    assert!(started.elapsed() >= Duration::from_millis(2500), "{:?}", started.elapsed());
    assert!(run.running());
    assert_eq!(run.files(), ["title_t01.mkv"]);
}

/// `Bad::Silent` prints its three lines, no progress and no read error, and hangs until it is killed.
#[test]
fn a_silent_title_prints_three_lines_and_hangs() {
    let h = tv(|_| {});
    spoil(h.tools(), &[(KEYS[2], Bad::Silent)]);
    let mut run = ByHand::rip(&h, KEYS[2]);
    let codes: Vec<String> = (0..3).map(|_| run.line().unwrap()[..8].to_string()).collect();
    assert_eq!(codes, ["MSG:1005", "MSG:3307", "MSG:5015"]);
    assert_eq!(run.lines.recv_timeout(Duration::from_millis(500)), Err(RecvTimeoutError::Timeout));
    assert!(run.running());
    assert_eq!(run.files(), ["title_t02.mkv"]);
}

/// An `on_spawn` action that owns a copy of the tools path restores the answers, and the very rip it runs before, whose
/// title was spoiled, reads well: the job files with one rip of each title.
#[test]
fn answers_restored_as_a_rip_starts_let_that_title_rip_well() {
    let h = tv(|_| {});
    spoil(h.tools(), &KEYS.map(|key| (key, Bad::Fails)));
    let tools = h.tools().to_path_buf();
    h.on_spawn(&["mkv", "disc:0", KEYS[0]], move || spoil(&tools, &[]));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(rips(&h), KEYS);
}

/// `spoil` leaves the other drive's answers good: with every title of `disc:0` spoiled, both discs of the season rip
/// well in `tok1` and are filed.
#[test]
fn both_discs_rip_well_in_the_other_drive() {
    let h = tv(|_| {});
    spoil(h.tools(), &KEYS.map(|key| (key, Bad::Fails)));
    for disc in [DISC, SECOND] {
        let id = run_job(&h, "tok1", disc);
        assert_eq!(h.state_of(&id), "Filed", "{disc}: {:?}", h.record(&id).message);
    }
    assert_eq!(rips(&h), [KEYS, KEYS].concat());
    assert_eq!(h.ejector().calls(), ["tok1", "tok1"]);
}
