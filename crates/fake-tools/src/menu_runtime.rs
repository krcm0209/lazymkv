//! `fake-menu-runtime`, the stand-in for the launcher and the driver in one (agent mode step 4, pull request 2,
//! Task 2; ST-3). Tests of the session tool start it where the real launcher would be started, so that no test
//! starts the real launcher, the real driver or Java. It is called as a launcher is called, reads a made-up menu from
//! `DISC/fake-menu.json`, plays the script of the session folder line by line and writes `log.txt` in the driver's
//! line form (the spelling that `lazymkv_core::menu::log` reads) and, in the launcher's form, a last line `SBRUN ...`.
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
/// The exit code for a link that cannot be made, so that a test can skip.
const EXIT_NO_LINK: u8 = 77;
/// The size of the filler of the `loud` fault.
const LOUD_BYTES: usize = 9 * 1024 * 1024;
/// The hidden mode of the `orphan` fault's copy: it only sleeps, holding the output streams it inherited.
const SLEEPER: &str = "--fake-menu-runtime-sleeper";
/// How long the `orphan` fault's copy sleeps before it exits on its own.
const SLEEPER_SECONDS: u64 = 20;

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
    let [disc, session, _program, disc_again, session_again, script, tail @ ..] = rest else { return None };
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
    Some(Launch { disc: disc.clone(), session: session.clone(), maxsec: tail[1].clone() })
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

/// The launcher's last line.
fn last_line(rc: u32, cause: &str, extra: &str, seconds: f64, left: u32) -> String {
    let peak = u32::from(seconds > 0.0);
    format!("SBRUN rc={rc} cause={cause}{extra} seconds={seconds:.1} peak_mb={peak} left={left} switches=mitigations")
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

/// Runs the made-up session and returns the exit code.
fn run(args: &[String]) -> Result<u8, String> {
    let launch = parse_launch(args).ok_or_else(|| "not in the launcher's form".to_string())?;
    let menu_path = Path::new(&launch.disc).join("fake-menu.json");
    let text = fs::read_to_string(&menu_path).map_err(|e| format!("fake-menu.json: {e}"))?;
    let menu: Menu = serde_json::from_str(&text).map_err(|e| format!("fake-menu.json: {e}"))?;
    let form = match menu.result.as_str() {
        "last-line" => Form::LastLine,
        "exit-code" => Form::ExitCode,
        other => return Err(format!("result {other}")),
    };
    let faulted = menu.fault_in.as_deref().is_none_or(|part| session_names(&launch.session).contains(part));
    let fault = menu.fault.as_deref().filter(|_| faulted);
    let known = [None, Some("refuse"), Some("busy"), Some("jvm"), Some("exit3"), Some("hang"), Some("no-line")];
    let more = [Some("left"), Some("log-link"), Some("big-ppm"), Some("loud"), Some("orphan")];
    let folder_faults = [Some("env"), Some("swap-folder"), Some("link-folder"), Some("lock-folder")];
    if !known.contains(&fault) && !more.contains(&fault) && !folder_faults.contains(&fault) {
        return Err(format!("fault {fault:?}"));
    }
    if fault == Some("refuse") {
        match form {
            Form::LastLine => println!("{}", last_line(64, "refused", " reason=space", 0.0, 0)),
            Form::ExitCode => eprintln!("sbrun: refused"),
        }
        return Ok(EXIT_REFUSED);
    }
    let session = Path::new(&launch.session);
    let script = fs::read_to_string(session.join("script.txt")).map_err(|e| format!("script.txt: {e}"))?;
    let mut given = args.join("\n");
    given.push('\n');
    fs::write(session.join("fake-args.txt"), given).map_err(|e| format!("fake-args.txt: {e}"))?;
    if fault == Some("busy") {
        println!("{}", last_line(70, "setup", " call=busy error=0", 0.0, 0));
        return Ok(70);
    }
    let (lines, pictures) = play(&menu, &launch, &script);
    let first_only = fault == Some("hang") || fault == Some("jvm");
    let written = if first_only {
        write_session(&launch, fault, &lines[..1], &[])
    } else {
        write_session(&launch, fault, &lines, &pictures)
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
    if let Err(code) = change_folder(&launch, fault) {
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
        Some("left") => (0, 1),
        _ => (0, 0),
    };
    match form {
        Form::ExitCode => {
            println!("{own}");
            Ok(rc)
        }
        Form::LastLine => {
            if fault != Some("no-line") {
                println!("{}", last_line(u32::from(rc), "exit", "", 1.0, extra_left));
            }
            Ok(rc)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == [SLEEPER] {
        std::thread::sleep(Duration::from_secs(SLEEPER_SECONDS));
        return ExitCode::SUCCESS;
    }
    match run(&args) {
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
