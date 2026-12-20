//! The launcher's command line (three forms) and the spelling rules for every path it is given.

use std::ffi::OsString;

use crate::line::Reason;

/// A path must have fewer characters than this (the trial's limit).
pub const PATH_LIMIT: usize = 1024;
/// An argument for the driver must have fewer characters than this (a quarter of the 32,768 of a command line).
pub const ARG_LIMIT: usize = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caps {
    pub time_s: u64,
    pub mem_mb: u64,
    pub write_mb: u64,
    pub free_floor_mb: u64,
    pub commit_floor_mb: u64,
}

impl Default for Caps {
    fn default() -> Caps {
        Caps { time_s: 360, mem_mb: 1024, write_mb: 2048, free_floor_mb: 4096, commit_floor_mb: 2048 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRequest {
    pub caps: Caps,
    pub programs: String,
    pub work: String,
    pub java_home: String,
    pub disc: String,
    pub session: String,
    pub program: String,
    pub rest: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Run(RunRequest),
    Setup { work: String },
    Teardown { work: String },
}

/// A refused command line. `setup` is true when the set-up or the tear-down was asked for with anything but
/// `--work DIR`: the line then is the set-up's own usage line, not a `SBRUN rc=64` line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub reason: Reason,
    pub setup: bool,
}

fn refuse(reason: Reason) -> Refusal {
    Refusal { reason, setup: false }
}

/// Reads a number as the trial did: ASCII digits only (no sign, no space, nothing after), and within `lo..=hi`.
fn number(text: &str, lo: u64, hi: u64) -> Result<u64, Refusal> {
    if !text.starts_with(|c: char| c.is_ascii_digit()) || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(refuse(Reason::Option));
    }
    match text.parse::<u64>() {
        Ok(v) if (lo..=hi).contains(&v) => Ok(v),
        _ => Err(refuse(Reason::Option)),
    }
}

/// Reads the command line (the program's own name already left out).
pub fn parse(args: &[OsString]) -> Result<Command, Refusal> {
    // An argument that is not valid Unicode cannot be spelled in printable ASCII.
    let args: Vec<&str> =
        args.iter().map(|a| a.to_str().ok_or(refuse(Reason::Ascii))).collect::<Result<_, _>>()?;
    if matches!(args.first(), Some(&"--setup") | Some(&"--teardown")) {
        let usage = Refusal { reason: Reason::Usage, setup: true };
        return match args[..] {
            ["--setup", "--work", dir] => Ok(Command::Setup { work: dir.to_string() }),
            ["--teardown", "--work", dir] => Ok(Command::Teardown { work: dir.to_string() }),
            _ => Err(usage),
        };
    }

    let mut caps = Caps::default();
    let (mut programs, mut work, mut java_home) = (None, None, None);
    let mut i = 0;
    while i < args.len() && args[i].starts_with("--") {
        let name = args[i];
        let value = args.get(i + 1).copied().ok_or(refuse(Reason::Option))?;
        match name {
            "--time-cap" => caps.time_s = number(value, 1, 86_400)?,
            "--mem-cap-mb" => caps.mem_mb = number(value, 16, 65_536)?,
            "--write-cap-mb" => caps.write_mb = number(value, 1, 1_048_576)?,
            "--free-floor-mb" => caps.free_floor_mb = number(value, 1, 1_048_576)?,
            "--commit-floor-mb" => caps.commit_floor_mb = number(value, 1, 1_048_576)?,
            "--programs" => programs = Some(value.to_string()),
            "--work" => work = Some(value.to_string()),
            "--java-home" => java_home = Some(value.to_string()),
            _ => return Err(refuse(Reason::Option)),
        }
        i += 2;
    }
    let positions = &args[i..];
    let (Some(programs), Some(work), Some(java_home)) = (programs, work, java_home) else {
        return Err(refuse(Reason::Usage));
    };
    if positions.len() < 3 {
        return Err(refuse(Reason::Usage));
    }
    let rest: Vec<String> = positions[3..].iter().map(|a| a.to_string()).collect();
    // The driver's own arguments get no spelling rule, only a length.
    if rest.iter().any(|a| a.encode_utf16().count() >= ARG_LIMIT) {
        return Err(refuse(Reason::Length));
    }
    Ok(Command::Run(RunRequest {
        caps,
        programs,
        work,
        java_home,
        disc: positions[0].to_string(),
        session: positions[1].to_string(),
        program: positions[2].to_string(),
        rest,
    }))
}

/// A name Windows reads as a device, with or without an extension.
fn is_device(part: &str) -> bool {
    // Windows drops spaces at the end of the base name before it compares.
    let base = part.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&base.as_str()) {
        return true;
    }
    let b = base.as_bytes();
    b.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && b[3].is_ascii_digit()
}

/// The spelling rules for every folder and for the program, in the trial's order of checks.
pub fn spelled(path: &str) -> Result<(), Reason> {
    let n = path.encode_utf16().count();
    if n == 0 || n >= PATH_LIMIT {
        return Err(Reason::Length);
    }
    if path.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7F) {
        return Err(Reason::Control);
    }
    if path.chars().any(|c| (c as u32) > 0x7E) {
        return Err(Reason::Ascii);
    }
    // Everything is printable ASCII from here on, so bytes are characters.
    let p = path.as_bytes();
    if p.len() < 4 || !p[0].is_ascii_alphabetic() || p[1] != b':' || p[2] != b'\\' {
        return Err(Reason::Absolute);
    }
    for &c in &p[2..] {
        if c == b':' {
            return Err(Reason::Colon);
        }
        if b"<>\"|?*/".contains(&c) {
            return Err(Reason::Character);
        }
    }
    for part in path[3..].split('\\') {
        if part.is_empty() {
            return Err(Reason::Empty);
        }
        if part == "." || part == ".." {
            return Err(Reason::Dots);
        }
        // A space is an ordinary character, except as the last one, where Windows would drop it.
        if part.ends_with('.') || part.ends_with(' ') {
            return Err(Reason::Trailing);
        }
        if is_device(part) {
            return Err(Reason::Device);
        }
    }
    Ok(())
}

/// The parts of `path` below `base`, compared part by part without regard to ASCII case; None when `path` is neither
/// `base` nor below it. Both are spelled paths (no empty part, no separator at the end).
pub fn parts_below<'a>(base: &str, path: &'a str) -> Option<Vec<&'a str>> {
    let b: Vec<&str> = base.split('\\').collect();
    let p: Vec<&str> = path.split('\\').collect();
    if p.len() < b.len() || !b.iter().zip(&p).all(|(x, y)| x.eq_ignore_ascii_case(y)) {
        return None;
    }
    Some(p[b.len()..].to_vec())
}

/// Whether the spelled path `path` is `base` or inside it, part by part without regard to ASCII case.
pub fn within(path: &str, base: &str) -> bool {
    parts_below(base, path).is_some()
}

/// The parts of `path` below the work folder `work`, for a disc tree (`top` is `disc`) or a session (`run`): strictly
/// below `WORK\top`, else `outside`; at most `depth` parts, else `deep`.
pub fn below<'a>(work: &str, path: &'a str, top: &str, depth: usize) -> Result<Vec<&'a str>, Reason> {
    let parts = parts_below(work, path).ok_or(Reason::Outside)?;
    if parts.len() < 2 || !parts[0].eq_ignore_ascii_case(top) {
        return Err(Reason::Outside);
    }
    if parts.len() > depth {
        return Err(Reason::Deep);
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(a: &[&str]) -> Vec<OsString> {
        a.iter().map(|s| OsString::from(*s)).collect()
    }

    fn run(a: &[&str]) -> RunRequest {
        match parse(&os(a)).unwrap() {
            Command::Run(r) => r,
            other => panic!("not a run: {other:?}"),
        }
    }

    fn refused(a: &[&str]) -> Refusal {
        parse(&os(a)).unwrap_err()
    }

    const BASE: [&str; 9] = [
        "--programs",
        r"C:\p",
        "--work",
        r"C:\w",
        "--java-home",
        r"C:\j",
        r"C:\w\disc",
        r"C:\w\run\s",
        r"C:\p\x.exe",
    ];

    fn with(opts: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = opts.iter().map(|s| s.to_string()).collect();
        v.extend(BASE.iter().map(|s| s.to_string()));
        v
    }

    fn parse_with(opts: &[&str]) -> Result<Command, Refusal> {
        let v: Vec<OsString> = with(opts).into_iter().map(OsString::from).collect();
        parse(&v)
    }

    // ---- spelled ----

    #[test]
    fn spelled_refuses_each_fault_with_its_word() {
        let long = format!(r"C:\{}", "a".repeat(1021));
        assert_eq!(long.chars().count(), 1024);
        let cases: Vec<(String, Reason)> = vec![
            ("".into(), Reason::Length),
            (long, Reason::Length),
            ("C:\\a\tb".into(), Reason::Control),
            ("C:\\a\u{7f}b".into(), Reason::Control),
            (r"C:\a\é".into(), Reason::Ascii),
            (r"a\b".into(), Reason::Absolute),
            (r"\\server\share\x".into(), Reason::Absolute),
            ("C:x".into(), Reason::Absolute),
            (r"C:\".into(), Reason::Absolute),
            (r"1:\abc".into(), Reason::Absolute),
            (r"C:\a:b".into(), Reason::Colon),
            (r"C:\a?b".into(), Reason::Character),
            (r"C:\a<b".into(), Reason::Character),
            (r"C:\a/b".into(), Reason::Character),
            (r#"C:\a"b"#.into(), Reason::Character),
            (r"C:\a\\b".into(), Reason::Empty),
            (r"C:\a\".into(), Reason::Empty),
            (r"C:\a\..\b".into(), Reason::Dots),
            (r"C:\a\.\b".into(), Reason::Dots),
            (r"C:\a.\b".into(), Reason::Trailing),
            (r"C:\a \b".into(), Reason::Trailing),
            (r"C:\a\NUL".into(), Reason::Device),
            (r"C:\a\com1.txt".into(), Reason::Device),
            (r"C:\a\Lpt9".into(), Reason::Device),
            (r"C:\a\conout$".into(), Reason::Device),
            (r"C:\a\NUL .txt".into(), Reason::Device),
            (r"C:\a\com1 .log".into(), Reason::Device),
            (r"C:\a\CON  .x".into(), Reason::Device),
            (r"C:\a\NUL .".into(), Reason::Trailing),
        ];
        for (p, want) in cases {
            assert_eq!(spelled(&p), Err(want), "{p:?}");
        }
    }

    #[test]
    fn spelled_accepts_good_paths_and_a_space_inside_a_part() {
        for p in [r"C:\Program Files\x y\z", r"C:\ a\b", r"c:\a.b\c-d_e", r"C:\a\com10", r"C:\a\console"] {
            assert_eq!(spelled(p), Ok(()), "{p:?}");
        }
    }

    #[test]
    fn spelled_keeps_the_trials_order_of_checks() {
        // control before ascii, ascii before absolute, absolute before colon, colon before the parts.
        assert_eq!(spelled("é\t"), Err(Reason::Control));
        assert_eq!(spelled("é"), Err(Reason::Ascii));
        assert_eq!(spelled(r"a:b"), Err(Reason::Absolute));
        assert_eq!(spelled(r"C:\a:?"), Err(Reason::Colon));
        assert_eq!(spelled(r"C:\..\a:"), Err(Reason::Colon));
        assert_eq!(spelled(r"C:\a\\..\nul."), Err(Reason::Empty));
        assert_eq!(spelled(r"C:\..\nul."), Err(Reason::Dots));
        assert_eq!(spelled(r"C:\nul.\x"), Err(Reason::Trailing));
        let long_bad = format!("é{}", "a".repeat(1100));
        assert_eq!(spelled(&long_bad), Err(Reason::Length));
    }

    // ---- where a path stands ----

    #[test]
    fn a_path_is_within_its_base_part_by_part_without_regard_to_case() {
        assert!(within(r"C:\w", r"C:\w"));
        assert!(within(r"C:\W\Run\x", r"c:\w\run"));
        assert!(!within(r"C:\wx", r"C:\w"));
        assert!(!within(r"C:\w", r"C:\w\run"));
        assert!(!within(r"D:\w\run", r"C:\w"));
        assert_eq!(parts_below(r"C:\w", r"C:\W\disc\a"), Some(vec!["disc", "a"]));
        assert_eq!(parts_below(r"C:\w", r"C:\w"), Some(vec![]));
    }

    #[test]
    fn a_disc_or_a_session_stands_strictly_below_its_top_and_at_most_four_parts_down() {
        let w = r"C:\w";
        assert_eq!(below(w, r"C:\w\disc\a", "disc", 4), Ok(vec!["disc", "a"]));
        assert_eq!(below(w, r"C:\W\RUN\a\b\c", "run", 4), Ok(vec!["RUN", "a", "b", "c"]));
        assert_eq!(below(w, r"C:\w\run\a\b\c\d", "run", 4), Err(Reason::Deep));
        assert_eq!(below(w, r"C:\w\disc", "disc", 4), Err(Reason::Outside));
        assert_eq!(below(w, r"C:\w\run\a", "disc", 4), Err(Reason::Outside));
        assert_eq!(below(w, r"C:\w\discs\a", "disc", 4), Err(Reason::Outside));
        assert_eq!(below(w, r"C:\other\disc\a", "disc", 4), Err(Reason::Outside));
        assert_eq!(below(w, r"C:\w", "run", 4), Err(Reason::Outside));
        assert_eq!(below(w, r"C:\wx\run\a", "run", 4), Err(Reason::Outside));
    }

    // ---- parse ----

    #[test]
    fn a_run_without_options_has_the_default_caps() {
        let r = match parse_with(&[]).unwrap() {
            Command::Run(r) => r,
            c => panic!("{c:?}"),
        };
        let want = Caps { time_s: 360, mem_mb: 1024, write_mb: 2048, free_floor_mb: 4096, commit_floor_mb: 2048 };
        assert_eq!(r.caps, want);
        assert_eq!(r.programs, r"C:\p");
        assert_eq!(r.work, r"C:\w");
        assert_eq!(r.java_home, r"C:\j");
        assert_eq!(r.disc, r"C:\w\disc");
        assert_eq!(r.session, r"C:\w\run\s");
        assert_eq!(r.program, r"C:\p\x.exe");
        assert!(r.rest.is_empty());
    }

    #[test]
    fn options_come_in_any_order_and_the_last_repeat_stands() {
        let r = run(&[
            "--commit-floor-mb", "3000", "--time-cap", "10", "--programs", r"C:\p", "--time-cap", "20",
            "--write-cap-mb", "5", "--mem-cap-mb", "16", "--free-floor-mb", "1048576", "--work", r"C:\w",
            "--java-home", r"C:\j", "D", "S", "P", "a b", "--not-an-option",
        ]);
        assert_eq!(r.caps, Caps { time_s: 20, mem_mb: 16, write_mb: 5, free_floor_mb: 1048576, commit_floor_mb: 3000 });
        assert_eq!((r.disc.as_str(), r.session.as_str(), r.program.as_str()), ("D", "S", "P"));
        assert_eq!(r.rest, vec!["a b".to_string(), "--not-an-option".to_string()]);
    }

    #[test]
    fn the_ends_of_every_range_are_accepted_and_one_past_is_not() {
        let ok = |o: &str, v: &str| parse_with(&[o, v]).is_ok();
        for (o, lo, hi) in [
            ("--time-cap", "1", "86400"),
            ("--mem-cap-mb", "16", "65536"),
            ("--write-cap-mb", "1", "1048576"),
            ("--free-floor-mb", "1", "1048576"),
            ("--commit-floor-mb", "1", "1048576"),
        ] {
            assert!(ok(o, lo) && ok(o, hi), "{o}");
            let below = (lo.parse::<u64>().unwrap() - 1).to_string();
            let above = (hi.parse::<u64>().unwrap() + 1).to_string();
            let others = ["", "+5", " 5", "5 ", "0x10", "-1", "1e3", "99999999999999999999999"];
            for bad in [below, above].into_iter().chain(others.iter().map(|s| s.to_string())) {
                let e = parse_with(&[o, &bad]).unwrap_err();
                assert_eq!(e, Refusal { reason: Reason::Option, setup: false }, "{o} {bad:?}");
            }
        }
    }

    #[test]
    fn a_missing_value_and_the_gone_switches_are_options() {
        let opt = Refusal { reason: Reason::Option, setup: false };
        assert_eq!(refused(&["--time-cap"]), opt);
        assert_eq!(refused(&["--programs"]), opt);
        assert_eq!(refused(&["--mitigations", "a", "b", "c"]), opt);
        assert_eq!(refused(&["--show-output", "a", "b", "c"]), opt);
        assert_eq!(refused(&["--bogus", "a", "b", "c"]), opt);
        assert_eq!(refused(&["--", "a", "b", "c"]), opt);
        assert_eq!(refused(&["--TIME-CAP", "5", "a", "b", "c"]), opt);
    }

    #[test]
    fn fewer_than_three_positions_or_a_missing_folder_option_is_usage() {
        let usage = Refusal { reason: Reason::Usage, setup: false };
        assert_eq!(refused(&[]), usage);
        let all = ["--programs", "P", "--work", "W", "--java-home", "J"];
        assert_eq!(refused(&[&all[..], &["D", "S"]].concat()), usage);
        assert_eq!(refused(&[&all[2..], &["D", "S", "X"]].concat()), usage);
        assert_eq!(refused(&[&all[..2], &all[4..], &["D", "S", "X"]].concat()), usage);
        assert_eq!(refused(&[&all[..4], &["D", "S", "X"]].concat()), usage);
        assert_eq!(refused(&["D", "S", "X"]), usage);
    }

    #[test]
    fn setup_and_teardown_take_only_work() {
        assert_eq!(parse(&os(&["--setup", "--work", r"C:\w"])), Ok(Command::Setup { work: r"C:\w".into() }));
        assert_eq!(parse(&os(&["--teardown", "--work", r"C:\w"])), Ok(Command::Teardown { work: r"C:\w".into() }));
        let su = Refusal { reason: Reason::Usage, setup: true };
        for a in [
            vec!["--setup"],
            vec!["--teardown"],
            vec!["--setup", "--work"],
            vec!["--setup", "--work", "W", "extra"],
            vec!["--teardown", "--work", "W", "--work", "W"],
            vec!["--setup", "--programs", "P"],
            vec!["--setup", "--with-profile"],
            vec!["--teardown", "W"],
        ] {
            assert_eq!(refused(&a), su, "{a:?}");
        }
    }

    #[test]
    fn a_driver_argument_of_8192_characters_is_refused_and_8191_is_not() {
        let ok = "a".repeat(8191);
        let bad = "a".repeat(8192);
        let mut v = with(&[]);
        v.push(ok);
        assert!(parse(&v.iter().map(OsString::from).collect::<Vec<_>>()).is_ok());
        v.push(bad);
        let e = parse(&v.iter().map(OsString::from).collect::<Vec<_>>()).unwrap_err();
        assert_eq!(e, Refusal { reason: Reason::Length, setup: false });
    }

    #[cfg(unix)]
    #[test]
    fn an_argument_that_is_not_unicode_is_ascii() {
        use std::os::unix::ffi::OsStringExt;
        let mut v: Vec<OsString> = with(&[]).into_iter().map(OsString::from).collect();
        v.push(OsString::from_vec(vec![0x66, 0xFF, 0x6F]));
        assert_eq!(parse(&v), Err(Refusal { reason: Reason::Ascii, setup: false }));
    }

    #[cfg(windows)]
    #[test]
    fn an_argument_that_is_not_unicode_is_ascii() {
        use std::os::windows::ffi::OsStringExt;
        let mut v: Vec<OsString> = with(&[]).into_iter().map(OsString::from).collect();
        v.push(OsString::from_wide(&[0x66, 0xD800, 0x6F]));
        assert_eq!(parse(&v), Err(Refusal { reason: Reason::Ascii, setup: false }));
    }
}
