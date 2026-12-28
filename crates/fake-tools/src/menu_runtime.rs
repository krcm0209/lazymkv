//! `fake-menu-runtime`, the stand-in for the launcher and the driver in one (agent mode step 4, pull request 2,
//! Task 2; ST-3). Tests of the session tool start it where the real launcher would be started, so that no test
//! starts the real launcher, the real driver or Java. It is called as a launcher is called, reads a made-up menu from
//! `DISC/fake-menu.json`, plays the script of the session folder line by line and writes `log.txt` in the driver's
//! line form (the spelling that `lazymkv_core::menu::log` reads) and, in the launcher's form, a last line `SBRUN ...`.
//! It also speaks the three forms of the launcher of a runtime file of the second form: a launch (`is_v2_launch`),
//! `--setup` and `--teardown`, whose answers `WORK/fake-launch.json` chooses (`Orders`).
//! A made-up `fault` makes one thing go wrong, in every session or, with `fault_in`, only in a session whose folder's
//! last two names, `ROLE/SESSION`, hold that text. It uses the standard library and `serde_json` only, never
//! canonicalizes a path and starts no thread. Only the fault `orphan` starts a process: a copy of itself that sleeps
//! about 20 s with the same output streams, then exits on its own.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use serde::Deserialize;

/// The exit code for a call that is not in the launcher's form (and for a refusal).
const EXIT_REFUSED: u8 = 64;
/// The exit code of the stand-in for a menu file it cannot read, or a fault it does not know.
const EXIT_BAD_MENU: u8 = 65;
/// The exit code of the second form for the free-space floor (the `refuse` fault).
const EXIT_FOLDERS: u8 = 65;
/// The exit code for a link that cannot be made, so that a test can skip.
const EXIT_NO_LINK: u8 = 77;
/// The size of the filler of the `loud` fault.
const LOUD_BYTES: usize = 9 * 1024 * 1024;
/// The hidden mode of the `orphan` fault's copy: it only sleeps, holding the output streams it inherited.
const SLEEPER: &str = "--fake-menu-runtime-sleeper";
/// How long the `orphan` fault's copy sleeps before it exits on its own.
const SLEEPER_SECONDS: u64 = 20;

/// The file of the work folder that says how the second form answers, and the files the stand-in keeps beside it: one
/// word a line for every call, and the number of busy answers already given.
const ORDERS_NAME: &str = "fake-launch.json";
const CALLS_NAME: &str = "fake-launch-calls.txt";
const BUSY_NAME: &str = "fake-launch-busy.txt";
/// The arguments of the last launch of the second form, one a line, in the work folder: a rebuilt session folder does
/// not keep its `fake-args.txt`.
const ARGS_NAME: &str = "fake-launch-args.txt";
/// The set-up's line when it worked, as the launcher words it, with a made-up identity.
const SET_UP_OK: &str = "SBRUN setup ok profile=1 removed_folder=0 removed_key=0 sid=S-1-15-2-1-2-3-4-5-6-7";
/// The word of the made-up test build: one of the launcher's own.
const LEFT_OUT: &str = " left_out=job";
/// The file the `leave-files` and `keep-out` faults leave in the session folder and two folders down.
const LEFT_NAME: &str = "left-by-program.bin";
/// The faults only the second form knows.
const V2_FAULTS: [&str; 5] = ["revoke", "test-build", "late-setup", "leave-files", "keep-out"];

/// What `WORK/fake-launch.json` says; a key left out means a set-up or removal that works and no busy answer.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Orders {
    /// `ok`, `fail`, `garbage`, `silent` or `test-build`.
    setup: Option<String>,
    /// `ok` or `fail`.
    teardown: Option<String>,
    /// So many calls, of any form, answer busy first.
    busy_first: u32,
}

/// The made-up menu in `DISC/fake-menu.json`.
#[derive(Debug, Deserialize)]
struct Menu {
    /// `last-line` or `exit-code`: how the result of the run is told.
    result: String,
    /// The state after the keys pressed so far, joined by one space (the key `""` when there is none).
    effects: BTreeMap<String, Effect>,
    /// The media clock (seconds) the state lines show.
    clock: f64,
    /// The width and height of a picture.
    frame: [u32; 2],
    #[serde(default)]
    fault: Option<String>,
    /// When given, `fault` applies only to a session whose folder's last two names (`session_names`) hold this text.
    #[serde(default)]
    fault_in: Option<String>,
}

/// The player's state after some keys.
#[derive(Clone, Debug, Deserialize)]
struct Effect {
    playlist: i64,
    audio: i64,
    pg: i64,
    pg_on: i64,
}

/// How the result is told.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    LastLine,
    ExitCode,
}

/// A call in the launcher's form.
#[derive(Debug, PartialEq)]
struct Launch {
    disc: String,
    session: String,
    program: String,
    maxsec: String,
}

/// Reads the launcher's form: `[--time-cap S] [--mitigations] DISC SESSION PROGRAM DISC SESSION SCRIPT -maxsec N
/// -persist DIR -region R -country C -menulang L -audiolang L -pglang L`, the options in either order, each at most
/// once, the second `DISC` and `SESSION` equal to the first and `SCRIPT` the session's `script.txt`.
fn parse_launch(args: &[String]) -> Option<Launch> {
    let mut rest = args;
    let (mut time_cap, mut mitigations) = (false, false);
    loop {
        match rest.first().map(String::as_str) {
            Some("--time-cap") if !time_cap => {
                rest.get(1)?.parse::<f64>().ok()?;
                time_cap = true;
                rest = &rest[2..];
            }
            Some("--mitigations") if !mitigations => {
                mitigations = true;
                rest = &rest[1..];
            }
            _ => break,
        }
    }
    parse_positions(rest)
}

/// Reads what follows the options, the same in either form of launch.
fn parse_positions(rest: &[String]) -> Option<Launch> {
    let [disc, session, program, disc_again, session_again, script, tail @ ..] = rest else { return None };
    if disc != disc_again || session != session_again || Path::new(script) != Path::new(session).join("script.txt") {
        return None;
    }
    let names = ["-maxsec", "-persist", "-region", "-country", "-menulang", "-audiolang", "-pglang"];
    if tail.len() != names.len() * 2 {
        return None;
    }
    for (pair, name) in tail.chunks(2).zip(names) {
        if pair[0] != name {
            return None;
        }
    }
    tail[1].parse::<f64>().ok()?;
    let (disc, session, program) = (disc.clone(), session.clone(), program.clone());
    Some(Launch { disc, session, program, maxsec: tail[1].clone() })
}

/// One line of the log: the time as the driver writes it (`[%9.3f] `) and the text.
fn stamped(seconds: f64, text: &str) -> String {
    format!("[{seconds:9.3}] {text}")
}

/// The line of a raw register word as the driver describes it.
fn register_text(register: u32, raw: u32) -> String {
    if register == 1 {
        let stream = raw & 0xff;
        if stream == 0xff || stream == 0 {
            format!("audio stream none({stream})")
        } else {
            format!("audio stream {stream}")
        }
    } else {
        let stream = raw & 0xfff;
        let display = if raw & 0x8000_0000 != 0 { "on" } else { "off" };
        if stream == 0xfff || stream == 0 {
            format!("subtitle stream none({stream}) display {display}")
        } else {
            format!("subtitle stream {stream} display {display}")
        }
    }
}

/// The picture a script has made so far, for the comparison of the next one.
struct Previous {
    hash: u64,
    label: String,
}

/// The made-up play of one script: the log lines, the pictures and the keys pressed so far.
struct Player<'a> {
    menu: &'a Menu,
    big_picture: bool,
    seconds: f64,
    keys: Vec<String>,
    lines: Vec<String>,
    pictures: Vec<(String, Vec<u8>)>,
    previous: Option<Previous>,
    registers: [Option<u32>; 2],
}

impl<'a> Player<'a> {
    fn new(menu: &'a Menu) -> Player<'a> {
        let big_picture = menu.fault.as_deref() == Some("big-ppm");
        Player {
            menu,
            big_picture,
            seconds: 0.0,
            keys: Vec::new(),
            lines: Vec::new(),
            pictures: Vec::new(),
            previous: None,
            registers: [None, None],
        }
    }

    fn line(&mut self, text: &str) {
        self.lines.push(stamped(self.seconds, text));
    }

    /// The state of the keys pressed so far; every number is -1 when the menu has no entry for them.
    fn effect(&self) -> Effect {
        let entry = self.menu.effects.get(&self.keys.join(" "));
        entry.cloned().unwrap_or(Effect { playlist: -1, audio: -1, pg: -1, pg_on: -1 })
    }

    fn press(&mut self, key: &str) {
        self.keys.push(key.to_string());
        self.line(&format!("KEY {key} -> 0"));
    }

    /// A picture whose every pixel is `(40 * keys pressed so far mod 256, 0, 0)`, its `SHOT` line and its `PIC` line.
    fn shot(&mut self, name: &str, label: &str) {
        let (width, height) = if self.big_picture && self.pictures.is_empty() {
            (5000, 5000)
        } else {
            (self.menu.frame[0], self.menu.frame[1])
        };
        let red = (40 * self.keys.len() % 256) as u8;
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        // A picture that says 5000 by 5000 carries a few pixels only: the header is what a reader must refuse.
        let pixels = if self.big_picture && width == 5000 { 10 } else { (width * height) as usize };
        bytes.extend((0..pixels).flat_map(|_| [red, 0, 0]));
        self.pictures.push((format!("{name}.ppm"), bytes));
        let nonblack = if red == 0 { 0 } else { u64::from(width) * u64::from(height) };
        self.line(&format!(
            "SHOT {name}.ppm {width}x{height} nonblack={nonblack} bbox=0,0-{width},{height} \
             (argb draws pg=0 ig=1 bg=0, yuv events=0)"
        ));
        let hash = u64::from(width) << 32 | u64::from(height) << 16 | u64::from(red);
        let shown = format!("hash={hash:016x} nonblack={nonblack}");
        let text = match &self.previous {
            None => format!("PIC {label}: FIRST {shown} content=0,0-{width},{height}"),
            Some(before) if before.hash == hash => format!("PIC {label}: SAME {shown} since [{}]", before.label),
            Some(before) => format!(
                "PIC {label}: CHANGED {shown} changed_area=0,0-{width},{height} ({width}x{height}, {} px) since [{}]",
                u64::from(width) * u64::from(height),
                before.label
            ),
        };
        self.line(&text);
        self.previous = Some(Previous { hash, label: label.to_string() });
    }

    /// The two register lines and a `STATE` line of the given kind.
    fn state(&mut self, kind: &str, with_registers: bool) {
        let effect = self.effect();
        if with_registers {
            let subtitle = (effect.pg as u32 & 0xfff) | if effect.pg_on == 1 { 0x8000_0000 } else { 0 };
            for (index, raw) in [(0, effect.audio as u32 & 0xff), (1, subtitle)] {
                let register = index as u32 + 1;
                let change = if self.registers[index] == Some(raw) { "same" } else { "CHANGED" };
                let was = self.registers[index].map_or("unknown".to_string(), |old| register_text(register, old));
                self.registers[index] = Some(raw);
                let now = register_text(register, raw);
                self.line(&format!("REG PSR{register} {now} (raw 0x{raw:08x}) by=disc-java {change}; was {was}"));
            }
        }
        self.line(&format!(
            "STATE({kind}) title=1 playlist={:05} playitem=0 chapter=1 audio={} pg={} pg_on={} ig=0 secaudio=0/0 \
             menu=0 popup=0 still=0 uo=0x0 kit=0x0 tell_time={:.3}s cur_title=1 eot=0 read_errors=0 broken_units=0",
            effect.playlist, effect.audio, effect.pg, effect.pg_on, self.menu.clock
        ));
    }

    /// One script line; comments (from a `#`) and blank lines are skipped, and a verb not known gives its line only.
    fn script_line(&mut self, number: usize, text: &str) {
        let words: Vec<&str> = text.split('#').next().unwrap_or("").split_whitespace().collect();
        let Some(verb) = words.first() else { return };
        self.seconds += 1.0;
        self.line(&format!("SCRIPT {number}: {}", words.join(" ")));
        let word = |index: usize| words.get(index).copied().unwrap_or("");
        match *verb {
            "key" => {
                let count = if words.len() >= 3 { word(2).parse().unwrap_or(0) } else { 1 };
                for _ in 0..count {
                    self.press(word(1));
                }
            }
            "keyshot" if words.len() >= 3 => {
                self.press(word(1));
                self.shot(word(2), &format!("line {number} keyshot {} -> shot {}", word(1), word(2)));
            }
            "shot" => self.shot(word(1), &format!("line {number} shot {}", word(1))),
            "state" => self.state("script", true),
            "until" if words.len() >= 3 => {
                let (awaited, max) = if words.len() >= 4 { (word(2), word(3)) } else { ("", word(2)) };
                let hit = word(1) == "PLAYLIST" && awaited.parse() == Ok(self.effect().playlist);
                let shown = if awaited.is_empty() { String::new() } else { format!(" {awaited}") };
                let ending = if hit {
                    "HIT after 0.10s".to_string()
                } else {
                    format!("TIMEOUT after {:.2}s", max.parse::<f64>().unwrap_or(0.0) / 1000.0)
                };
                self.line(&format!("until {}{shown}: {ending}", word(1)));
            }
            _ => {}
        }
    }
}

/// The first log line, the one the driver writes before anything else.
fn start_line(launch: &Launch) -> String {
    format!(
        "menu_drive start: libbluray 1.3.4 disc={} speed=1.00 mask=0x0 rate_cap=0.0MB/s clips=VIRTUAL(null packets) \
         maxsec={}",
        launch.disc, launch.maxsec
    )
}

/// The whole made-up play: the log lines (the first is the start line) and the pictures.
fn play(menu: &Menu, launch: &Launch, script: &str) -> (Vec<String>, Vec<(String, Vec<u8>)>) {
    let mut player = Player::new(menu);
    player.line(&start_line(launch));
    for (index, text) in script.lines().enumerate() {
        player.script_line(index + 1, text);
    }
    player.seconds += 1.0;
    player.state("end", false);
    player.line("closed");
    (player.lines, player.pictures)
}

/// A launch's line up to its count of processes left: all of it that the two forms share.
fn result_line(rc: u32, cause: &str, extra: &str, seconds: f64, left: u32) -> String {
    let peak = u32::from(seconds > 0.0);
    format!("SBRUN rc={rc} cause={cause}{extra} seconds={seconds:.1} peak_mb={peak} left={left}")
}

/// The launcher's last line in the first form.
fn last_line(rc: u32, cause: &str, extra: &str, seconds: f64, left: u32) -> String {
    format!("{} switches=mitigations", result_line(rc, cause, extra, seconds, left))
}

fn write_text(path: &Path, lines: &[String]) -> io::Result<()> {
    let mut file = BufWriter::new(fs::File::create(path)?);
    for line in lines {
        writeln!(file, "{line}")?;
    }
    file.flush()
}

/// Makes `link` a symbolic link to `target`.
#[cfg(unix)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// Makes `link` a symbolic link to `target`.
#[cfg(windows)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_file(target, link)
}

/// The nine MiB of plain filler lines of the `loud` fault.
fn write_filler() -> io::Result<()> {
    let line = "filler line of the made-up runtime, plain ASCII only\n";
    let mut out = BufWriter::new(io::stdout().lock());
    for _ in 0..LOUD_BYTES / line.len() + 1 {
        out.write_all(line.as_bytes())?;
    }
    out.flush()
}

/// Writes the log (a link to a file beside the session folder for `log-link`) and the pictures. `Err` holds the exit
/// code to end with: 77 where a link cannot be made, 65 when a file cannot be written.
fn write_session(
    launch: &Launch,
    fault: Option<&str>,
    lines: &[String],
    pictures: &[(String, Vec<u8>)],
) -> Result<(), u8> {
    let session = Path::new(&launch.session);
    let log = session.join("log.txt");
    if fault == Some("log-link") {
        let mut outside = PathBuf::from(&launch.session).into_os_string();
        outside.push("-outside.txt");
        let outside = std::path::absolute(&outside).map_err(|_| EXIT_BAD_MENU)?;
        write_text(&outside, lines).map_err(|_| EXIT_BAD_MENU)?;
        make_link(&outside, &log).map_err(|_| EXIT_NO_LINK)?;
    } else {
        write_text(&log, lines).map_err(|_| EXIT_BAD_MENU)?;
    }
    for (name, bytes) in pictures {
        fs::write(session.join(name), bytes).map_err(|_| EXIT_BAD_MENU)?;
    }
    Ok(())
}

/// The faults that change the session folder after it was written: `swap-folder` moves it to `SESSION-moved` and makes
/// a new empty folder in its place; `link-folder` moves it so and puts a link to it in its place (77 where a link
/// cannot be made); `lock-folder`, on Unix only, takes every permission off it. `Err` holds the exit code to end with.
fn change_folder(launch: &Launch, fault: Option<&str>) -> Result<(), u8> {
    let session = Path::new(&launch.session);
    let mut moved = PathBuf::from(&launch.session).into_os_string();
    moved.push("-moved");
    let moved = PathBuf::from(moved);
    match fault {
        Some("swap-folder") => {
            fs::rename(session, &moved).map_err(|_| EXIT_BAD_MENU)?;
            fs::create_dir(session).map_err(|_| EXIT_BAD_MENU)
        }
        Some("link-folder") => {
            fs::rename(session, &moved).map_err(|_| EXIT_BAD_MENU)?;
            let target = std::path::absolute(&moved).map_err(|_| EXIT_BAD_MENU)?;
            make_dir_link(&target, session).map_err(|_| EXIT_NO_LINK)
        }
        #[cfg(unix)]
        Some("lock-folder") => {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(session, fs::Permissions::from_mode(0o000)).map_err(|_| EXIT_BAD_MENU)
        }
        _ => Ok(()),
    }
}

/// Makes `link` a symbolic link to the folder `target`.
#[cfg(unix)]
fn make_dir_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// Makes `link` a symbolic link to the folder `target`.
#[cfg(windows)]
fn make_dir_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

/// The last two names of the session folder's path, as `ROLE/SESSION` (`replay-1/r001`): where `fault_in` is looked
/// for. The folders above them are left out, as their names are a test's own: a test's scratch folder is named after
/// its tag and process id, so `run-left-replay` and a process id that begins with 1 would hold `replay-1`.
fn session_names(session: &str) -> String {
    let names: Vec<String> = Path::new(session).iter().map(|name| name.to_string_lossy().into_owned()).collect();
    names[names.len().saturating_sub(2)..].join("/")
}

/// Which form the launch that plays a session has.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// The first form, whose menu says how the result is told.
    V1(Form),
    /// The second form, always a last line. `made` when the session folder was missing and the stand-in made it.
    V2 { made: bool },
}

/// The menu of the disc tree `disc`, and how its result is told in the first form.
fn read_menu(disc: &str) -> Result<(Menu, Form), String> {
    let path = Path::new(disc).join("fake-menu.json");
    let text = fs::read_to_string(&path).map_err(|e| format!("fake-menu.json: {e}"))?;
    let menu: Menu = serde_json::from_str(&text).map_err(|e| format!("fake-menu.json: {e}"))?;
    let form = match menu.result.as_str() {
        "last-line" => Form::LastLine,
        "exit-code" => Form::ExitCode,
        other => return Err(format!("result {other}")),
    };
    Ok((menu, form))
}

/// The menu's fault, when it applies to this session and the launch's form knows it.
fn fault_of<'a>(menu: &'a Menu, session: &str, shape: Shape) -> Result<Option<&'a str>, String> {
    let faulted = menu.fault_in.as_deref().is_none_or(|part| session_names(session).contains(part));
    let fault = menu.fault.as_deref().filter(|_| faulted);
    let known = [None, Some("refuse"), Some("busy"), Some("jvm"), Some("exit3"), Some("hang"), Some("no-line")];
    let more = [Some("left"), Some("log-link"), Some("big-ppm"), Some("loud"), Some("orphan")];
    let folder_faults = [Some("env"), Some("swap-folder"), Some("link-folder"), Some("lock-folder")];
    let second = matches!(shape, Shape::V2 { .. }) && fault.is_some_and(|word| V2_FAULTS.contains(&word));
    if !known.contains(&fault) && !more.contains(&fault) && !folder_faults.contains(&fault) && !second {
        return Err(format!("fault {fault:?}"));
    }
    Ok(fault)
}

/// Runs the made-up session of a launch in the first form and returns the exit code.
fn run_v1(args: &[String]) -> Result<u8, String> {
    let launch = parse_launch(args).ok_or_else(|| "not in the launcher's form".to_string())?;
    let (menu, form) = read_menu(&launch.disc)?;
    session_run(args, &launch, &menu, Shape::V1(form))
}

/// The arguments as they are written down, one a line.
fn given(args: &[String]) -> String {
    args.join("\n") + "\n"
}

/// Plays the session of a launch that was read, in either form, and returns the exit code.
fn session_run(args: &[String], launch: &Launch, menu: &Menu, shape: Shape) -> Result<u8, String> {
    let fault = fault_of(menu, &launch.session, shape)?;
    let (form, made) = match shape {
        Shape::V1(form) => (form, false),
        Shape::V2 { made } => (Form::LastLine, made),
    };
    let v2 = matches!(shape, Shape::V2 { .. });
    // The second form has answered `refuse` and `busy` before it comes here.
    if fault == Some("refuse") {
        match form {
            Form::LastLine => println!("{}", last_line(64, "refused", " reason=space", 0.0, 0)),
            Form::ExitCode => eprintln!("sbrun: refused"),
        }
        return Ok(EXIT_REFUSED);
    }
    let session = Path::new(&launch.session);
    let script = match fs::read_to_string(session.join("script.txt")) {
        // A session folder the stand-in has just made holds no script: there is nothing to play.
        Err(error) if made && error.kind() == io::ErrorKind::NotFound => String::new(),
        read => read.map_err(|e| format!("script.txt: {e}"))?,
    };
    fs::write(session.join("fake-args.txt"), given(args)).map_err(|e| format!("fake-args.txt: {e}"))?;
    if fault == Some("busy") {
        println!("{}", last_line(70, "setup", " call=busy error=0", 0.0, 0));
        return Ok(70);
    }
    let (lines, pictures) = play(menu, launch, &script);
    let first_only = fault == Some("hang") || fault == Some("jvm");
    let written = if first_only {
        write_session(launch, fault, &lines[..1], &[])
    } else {
        write_session(launch, fault, &lines, &pictures)
    };
    if let Err(code) = written {
        return Ok(code);
    }
    if fault == Some("hang") {
        loop {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    if fault == Some("env") {
        // The names only, never the values, which hold the account's own; PATH alone with its value.
        let mut names: Vec<String> = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned()).collect();
        // PATH's value too, so a test can see the launcher's own.
        names.push(format!("PATH={}", std::env::var_os("PATH").unwrap_or_default().to_string_lossy()));
        write_text(&session.join("fake-env.txt"), &names).map_err(|e| format!("fake-env.txt: {e}"))?;
    }
    let own = format!("fake-menu-runtime: played {} script lines", script.lines().count());
    if form == Form::LastLine {
        fs::write(session.join("stdout.txt"), format!("{own}\n")).map_err(|e| format!("stdout.txt: {e}"))?;
    }
    if fault == Some("leave-files") || fault == Some("keep-out") {
        leave_files(session, fault == Some("keep-out")).map_err(|e| format!("left files: {e}"))?;
    }
    if let Err(code) = change_folder(launch, fault) {
        return Ok(code);
    }
    if fault == Some("orphan") {
        // A copy of this program that outlives it and keeps both output streams open, as a process a disc's program
        // started could.
        let program = std::env::current_exe().map_err(|e| format!("own program: {e}"))?;
        let mut sleeper = Command::new(program);
        sleeper.arg(SLEEPER).stdin(Stdio::null()).stdout(Stdio::inherit()).stderr(Stdio::inherit());
        sleeper.spawn().map_err(|e| format!("sleeper: {e}"))?;
    }
    if fault == Some("loud") {
        write_filler().map_err(|e| format!("standard output: {e}"))?;
    }
    let (rc, extra_left): (u8, u32) = match fault {
        Some("jvm") => (66, 0),
        Some("exit3") => (3, 0),
        // A process left in the second form is the launcher's own failure.
        Some("left") if v2 => (70, 1),
        Some("left") => (0, 1),
        Some("late-setup") => (70, 0),
        // The grants could not be taken away after the program ended: the launcher's own failure.
        Some("revoke") if v2 => (70, 0),
        _ => (0, 0),
    };
    match form {
        Form::ExitCode => {
            println!("{own}");
            Ok(rc)
        }
        Form::LastLine => {
            if fault != Some("no-line") {
                let rc = u32::from(rc);
                let line = match shape {
                    Shape::V1(_) => last_line(rc, "exit", "", 1.0, extra_left),
                    Shape::V2 { .. } => end_line(rc, fault, extra_left),
                };
                println!("{line}");
            }
            Ok(rc)
        }
    }
}

/// The last line of a launch of the second form that came to its end: the optional words, then the window station's.
fn end_line(rc: u32, fault: Option<&str>, left: u32) -> String {
    let line = match fault {
        // The program never started.
        Some("late-setup") => result_line(rc, "setup", " call=CreateProcessAsUserW error=267", 0.0, left),
        Some("revoke") => result_line(rc, "setup", " call=walk_depth error=111", 1.0, left),
        Some("left") => result_line(rc, "setup", " call=job_not_empty error=1", 1.0, left),
        _ => result_line(rc, "exit", "", 1.0, left),
    };
    let words = match fault {
        Some("test-build") => LEFT_OUT,
        // The program's own code is kept, with the word that it ran.
        Some("revoke") => " program_rc=0 ran=1 revoke=failed",
        Some("left") => " program_rc=0 ran=1",
        _ => "",
    };
    format!("{line}{words} station=new")
}

/// What a disc's program could leave: a file in the session folder and one in `state/deep`. With `keep_out`, on Unix,
/// `state` loses the right to write in it, so that the session folder cannot be deleted.
fn leave_files(session: &Path, keep_out: bool) -> io::Result<()> {
    let deep = session.join("state").join("deep");
    fs::create_dir_all(&deep)?;
    fs::write(session.join(LEFT_NAME), b"left")?;
    fs::write(deep.join(LEFT_NAME), b"left")?;
    #[cfg(unix)]
    if keep_out {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(session.join("state"), fs::Permissions::from_mode(0o500))?;
    }
    #[cfg(not(unix))]
    let _ = keep_out;
    Ok(())
}

/// True for a launch of the second form: it has `--programs`.
fn is_v2_launch(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--programs")
}

/// What `WORK/fake-launch.json` says; all as when it is not there.
fn orders(work: &Path) -> Result<Orders, String> {
    match fs::read_to_string(work.join(ORDERS_NAME)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{ORDERS_NAME}: {e}")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Orders::default()),
        Err(error) => Err(format!("{ORDERS_NAME}: {error}")),
    }
}

/// Writes the call's word down.
fn note_call(work: &Path, word: &str) -> Result<(), String> {
    let calls = fs::OpenOptions::new().append(true).create(true).open(work.join(CALLS_NAME));
    calls.and_then(|mut file| writeln!(file, "{word}")).map_err(|e| format!("{CALLS_NAME}: {e}"))
}

/// Whether this call is one that is answered busy, and counted if so. The number of busy answers given is kept in a
/// file, as every call is a process of its own.
fn take_busy(work: &Path, orders: &Orders) -> Result<bool, String> {
    let given = fs::read_to_string(work.join(BUSY_NAME)).ok().and_then(|text| text.parse().ok()).unwrap_or(0u32);
    let busy = given < orders.busy_first;
    if busy {
        fs::write(work.join(BUSY_NAME), (given + 1).to_string()).map_err(|e| format!("{BUSY_NAME}: {e}"))?;
    }
    Ok(busy)
}

/// `--setup --work DIR` or `--teardown --work DIR`: one line and its exit code, as `WORK/fake-launch.json` orders.
fn set_up_form(args: &[String]) -> Result<u8, String> {
    let word = if args[0] == "--setup" { "setup" } else { "teardown" };
    let failed = |call: &str, error: u32, code: u8| {
        println!("SBRUN {word} failed call={call} error={error}");
        Ok(code)
    };
    let [_, option, work] = args else { return failed("usage", 0, EXIT_REFUSED) };
    if option != "--work" {
        return failed("usage", 0, EXIT_REFUSED);
    }
    let work = Path::new(work);
    if !work.is_dir() {
        return failed("missing", 0, EXIT_REFUSED);
    }
    note_call(work, word)?;
    let orders = orders(work)?;
    if take_busy(work, &orders)? {
        return failed("busy", 32, 70);
    }
    let order = if word == "setup" { orders.setup } else { orders.teardown };
    match (word, order.as_deref().unwrap_or("ok")) {
        ("setup", "ok") => println!("{SET_UP_OK}"),
        ("setup", "fail") => return failed("CreateAppContainerProfile", 5, 70),
        ("setup", "garbage") => println!("SBRUN setup done"),
        ("setup", "silent") => {}
        ("setup", "test-build") => {
            println!("SBRUN setup failed call=test_build error=0{LEFT_OUT}");
            return Ok(70);
        }
        ("teardown", "ok") => println!("SBRUN teardown ok"),
        ("teardown", "fail") => return failed("walk_depth", 111, 70),
        (_, other) => return Err(format!("{ORDERS_NAME}: {word} {other}")),
    }
    Ok(0)
}

/// A launch of the second form, as its options and places give it.
struct LaunchV2 {
    programs: PathBuf,
    work: PathBuf,
    java_home: PathBuf,
    launch: Launch,
}

/// Reads `[--time-cap S] [--mem-cap-mb N] [--write-cap-mb N] [--free-floor-mb N] [--commit-floor-mb N] --programs DIR
/// --work DIR --java-home DIR` and the places of the first form's launch. A repeated option's last value stands. `Err`
/// holds the launcher's word for the refusal.
fn parse_v2(args: &[String]) -> Result<LaunchV2, &'static str> {
    let (mut programs, mut work, mut java_home) = (None, None, None);
    let mut rest = args;
    while let Some(name) = rest.first().filter(|arg| arg.starts_with("--")) {
        let value = rest.get(1).ok_or("option")?;
        match name.as_str() {
            "--time-cap" => number(value, 1, 86_400)?,
            "--mem-cap-mb" => number(value, 16, 65_536)?,
            "--write-cap-mb" | "--free-floor-mb" | "--commit-floor-mb" => number(value, 1, 1_048_576)?,
            "--programs" => programs = Some(PathBuf::from(value)),
            "--work" => work = Some(PathBuf::from(value)),
            "--java-home" => java_home = Some(PathBuf::from(value)),
            _ => return Err("option"),
        }
        rest = &rest[2..];
    }
    let (Some(programs), Some(work), Some(java_home)) = (programs, work, java_home) else { return Err("usage") };
    let launch = parse_positions(rest).ok_or("usage")?;
    Ok(LaunchV2 { programs, work, java_home, launch })
}

/// A number as the launcher reads it: ASCII digits only, within `low..=high`.
fn number(text: &str, low: u64, high: u64) -> Result<(), &'static str> {
    let digits = text.bytes().all(|byte| byte.is_ascii_digit());
    let fits = text.parse().is_ok_and(|value: u64| (low..=high).contains(&value));
    if digits && fits {
        Ok(())
    } else {
        Err("option")
    }
}

/// `path` strictly below `work/top` and at most four parts below `work`, by its names alone.
fn placed(work: &Path, top: &str, path: &str) -> Result<(), &'static str> {
    let below = Path::new(path).strip_prefix(work.join(top)).map_err(|_| "outside")?;
    let parts = below.components().count();
    if parts == 0 {
        return Err("outside");
    }
    // `top` is the first part.
    if parts + 1 > 4 {
        return Err("deep");
    }
    Ok(())
}

/// The launcher's rules for the folders and the program, in its order; `Err` holds its word.
fn check_places(call: &LaunchV2) -> Result<(), &'static str> {
    let launch = &call.launch;
    let folders = [&call.programs, &call.work, &call.java_home].map(|path| path.to_string_lossy());
    let paths = [&launch.disc, &launch.session, &launch.program].map(String::as_str);
    // The spelling comes first, for every path; of its rules only the one for `.` and `..` is here.
    if folders.iter().map(AsRef::as_ref).chain(paths).any(has_dots) {
        return Err("dots");
    }
    placed(&call.work, "disc", &launch.disc)?;
    placed(&call.work, "run", &launch.session)?;
    let above = Path::new(&launch.session).parent().is_some_and(Path::is_dir);
    let folders = [&call.programs, &call.work, &call.java_home];
    if !folders.iter().all(|folder| folder.is_dir()) || !Path::new(&launch.disc).is_dir() || !above {
        return Err("missing");
    }
    let program = Path::new(&launch.program);
    let exe = program.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if program.parent() != Some(call.programs.as_path()) || !exe || !program.is_file() {
        return Err("program");
    }
    Ok(())
}

/// True when a part of `path` is `.` or `..`.
fn has_dots(path: &str) -> bool {
    path.split(std::path::is_separator).any(|part| part == "." || part == "..")
}

/// Runs the made-up session of a launch of the second form and returns the exit code.
fn run_v2(args: &[String]) -> Result<u8, String> {
    let refused = |word: &str| {
        let extra = format!(" reason={word}");
        println!("{}", result_line(u32::from(EXIT_REFUSED), "refused", &extra, 0.0, 0));
        Ok(EXIT_REFUSED)
    };
    let call = match parse_v2(args) {
        Ok(call) => call,
        Err(word) => return refused(word),
    };
    if call.work.is_dir() {
        note_call(&call.work, "launch")?;
        fs::write(call.work.join(ARGS_NAME), given(args)).map_err(|e| format!("{ARGS_NAME}: {e}"))?;
    }
    // As the launcher: everything is placed, then the lock is taken, then the floors are looked at.
    if let Err(word) = check_places(&call) {
        return refused(word);
    }
    let busy = || {
        println!("{}", result_line(70, "setup", " call=busy error=32", 0.0, 0));
        Ok(70)
    };
    if take_busy(&call.work, &orders(&call.work)?)? {
        return busy();
    }
    let (menu, _) = read_menu(&call.launch.disc)?;
    match fault_of(&menu, &call.launch.session, Shape::V2 { made: false })? {
        Some("busy") => return busy(),
        Some("refuse") => {
            // No room: the launcher's free-space floor.
            println!("{}", result_line(u32::from(EXIT_FOLDERS), "folders", " reason=space", 0.0, 0));
            return Ok(EXIT_FOLDERS);
        }
        _ => {}
    }
    let session = Path::new(&call.launch.session);
    let made = !session.exists();
    if made {
        fs::create_dir(session).map_err(|e| format!("session folder: {e}"))?;
    }
    session_run(args, &call.launch, &menu, Shape::V2 { made })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == [SLEEPER] {
        std::thread::sleep(Duration::from_secs(SLEEPER_SECONDS));
        return ExitCode::SUCCESS;
    }
    let ran = match args.first().map(String::as_str) {
        Some("--setup" | "--teardown") => set_up_form(&args),
        _ if is_v2_launch(&args) => run_v2(&args),
        _ => run_v1(&args),
    };
    match ran {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("fake-menu-runtime: {message}");
            ExitCode::from(if message.starts_with("not in") { EXIT_REFUSED } else { EXIT_BAD_MENU })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch_args(session: &str) -> Vec<String> {
        let script = Path::new(session).join("script.txt");
        let mut args: Vec<String> = ["d01", session, "driver.exe", "d01", session, script.to_str().unwrap()]
            .map(String::from)
            .to_vec();
        let tail = "-maxsec 60 -persist p -region A -country US -menulang eng -audiolang eng -pglang eng";
        args.extend(tail.split(' ').map(String::from));
        args
    }

    #[test]
    fn the_launcher_form_is_read_with_either_order_of_its_options() {
        let plain = launch_args("s");
        assert_eq!(parse_launch(&plain).map(|l| l.maxsec), Some("60".to_string()));
        for lead in [["--time-cap", "9", "--mitigations"].as_slice(), &["--mitigations", "--time-cap", "9"]] {
            let args: Vec<String> = lead.iter().map(|a| a.to_string()).chain(plain.clone()).collect();
            assert!(parse_launch(&args).is_some(), "{lead:?}");
        }
    }

    #[test]
    fn a_repeated_option_or_a_changed_word_is_not_the_launcher_form() {
        let plain = launch_args("s");
        let mut twice: Vec<String> = ["--mitigations", "--mitigations"].map(String::from).to_vec();
        twice.extend(plain.clone());
        assert_eq!(parse_launch(&twice), None);
        let mut other_session = plain.clone();
        other_session[4] = "t".to_string();
        assert_eq!(parse_launch(&other_session), None);
        assert_eq!(parse_launch(&plain[..plain.len() - 1]), None);
    }

    #[test]
    fn fault_in_is_looked_for_in_the_sessions_last_two_names_only() {
        let job = Path::new("tmp").join("lazymkv-test-run-left-replay-12345-0").join("root").join("run").join("job1");
        let explorer = job.join("explorer-1").join("e001");
        assert_eq!(session_names(explorer.to_str().unwrap()), "explorer-1/e001");
        assert_eq!(session_names(job.join("replay-1").join("r001").to_str().unwrap()), "replay-1/r001");
        assert_eq!(session_names("e001"), "e001");
    }

    #[test]
    fn a_time_is_written_in_nine_columns_with_three_decimals() {
        assert_eq!(stamped(1.0, "x"), "[    1.000] x");
        assert_eq!(stamped(123456.5, "x"), "[123456.500] x");
    }

    #[test]
    fn a_register_is_described_as_the_driver_describes_it() {
        assert_eq!(register_text(1, 0xff), "audio stream none(255)");
        assert_eq!(register_text(1, 2), "audio stream 2");
        assert_eq!(register_text(2, 0xfff), "subtitle stream none(4095) display off");
        assert_eq!(register_text(2, 0x8000_0003), "subtitle stream 3 display on");
    }
}
