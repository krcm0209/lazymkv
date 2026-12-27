//! The environment block and the command line the launcher gives the program it starts.

use crate::line::Reason;

pub struct EnvRequest {
    pub session: String,
    pub programs: String,
    pub java_home: String,
    pub system_root: String,
}

/// `JAVA_TOOL_OPTIONS` may hold at most this many bytes (the Java runtime's own limit is near it).
const OPTIONS_LIMIT: usize = 1000;
/// The environment block may hold at most this many UTF-16 units, as the trial's buffer did.
const ENV_LIMIT: usize = 65_536;
/// A command line may hold at most this many UTF-16 units, as the trial's buffer did (the system's own limit).
#[cfg(windows)]
pub const COMMAND_LINE_LIMIT: usize = 32_768;

/// The environment, built from nothing: twelve variables, sorted without regard to case, then a last zero.
/// The two paths inside `JAVA_TOOL_OPTIONS` are in double quotes (a path cannot hold one).
pub fn block(req: &EnvRequest) -> Result<Vec<u16>, Reason> {
    let (s, p, j, r) = (&req.session, &req.programs, &req.java_home, &req.system_root);
    // A double quote would end the quoting in the options: refuse it here, whatever the caller checked.
    if [s, p, j, r].iter().any(|v| v.contains('"')) {
        return Err(Reason::Character);
    }
    let options = format!(
        "-XX:-UsePerfData -XX:+DisableAttachMechanism -Djava.io.tmpdir=\"{s}\\tmp\" -Duser.home=\"{s}\\home\" \
         -Dfile.encoding=UTF-8 -Dsun.jnu.encoding=UTF-8"
    );
    if options.len() > OPTIONS_LIMIT {
        return Err(Reason::Length);
    }
    let mut vars: Vec<(&str, String)> = vec![
        ("APPDATA", format!("{s}\\home\\AppData\\Roaming")),
        ("JAVA_HOME", j.clone()),
        ("JAVA_TOOL_OPTIONS", options),
        ("LIBBLURAY_CACHE_ROOT", format!("{s}\\cache")),
        ("LIBBLURAY_CP", format!("{p}\\java\\")),
        ("LIBBLURAY_PERSISTENT_ROOT", format!("{s}\\persist")),
        ("LOCALAPPDATA", format!("{s}\\home\\AppData\\Local")),
        ("PATH", format!("{p};{j}\\bin;{j}\\bin\\server;{r}\\System32")),
        ("SystemRoot", r.clone()),
        ("TEMP", format!("{s}\\tmp")),
        ("TMP", format!("{s}\\tmp")),
        ("USERPROFILE", format!("{s}\\home")),
    ];
    vars.sort_by_key(|(name, _)| name.to_uppercase());
    let mut out: Vec<u16> = Vec::new();
    for (name, value) in &vars {
        out.extend(format!("{name}={value}").encode_utf16());
        out.push(0);
    }
    out.push(0);
    if out.len() > ENV_LIMIT {
        return Err(Reason::Length);
    }
    Ok(out)
}

/// Adds one argument as `CommandLineToArgvW` reads it back: quoted when empty or holding a space, a tab, a
/// line feed, a vertical tab or a double quote; inside quotes, backslashes before a quote are doubled (and the
/// quote is escaped) and so are those before the closing quote.
fn add_argument(out: &mut String, arg: &str) {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0B', '"']) {
        out.push_str(arg);
        return;
    }
    out.push('"');
    let mut slashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat('\\').take(slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat('\\').take(slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat('\\').take(slashes * 2));
    out.push('"');
}

/// The command line of the program: its path, then each argument, ending in one zero. The caller refuses a
/// result longer than `COMMAND_LINE_LIMIT` units.
pub fn command_line(program: &str, rest: &[String]) -> Vec<u16> {
    let mut s = String::new();
    add_argument(&mut s, program);
    for a in rest {
        s.push(' ');
        add_argument(&mut s, a);
    }
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn req(session: &str) -> EnvRequest {
        EnvRequest {
            session: session.into(),
            programs: r"C:\P".into(),
            java_home: r"C:\J".into(),
            system_root: r"C:\R".into(),
        }
    }

    /// Splits a block into its entries, checking that it ends in two zeros and holds no other empty entry.
    fn entries(b: &[u16]) -> Vec<String> {
        assert!(b.ends_with(&[0, 0]));
        let body = &b[..b.len() - 1];
        body.split(|c| *c == 0)
            .filter(|p| !p.is_empty())
            .map(|p| String::from_utf16(p).unwrap())
            .collect::<Vec<_>>()
    }

    #[test]
    fn the_block_has_the_twelve_variables_in_order() {
        let b = block(&req(r"C:\W\run\S")).unwrap();
        let got = entries(&b);
        let names: Vec<&str> = got.iter().map(|e| e.split('=').next().unwrap()).collect();
        assert_eq!(
            names,
            [
                "APPDATA", "JAVA_HOME", "JAVA_TOOL_OPTIONS", "LIBBLURAY_CACHE_ROOT", "LIBBLURAY_CP",
                "LIBBLURAY_PERSISTENT_ROOT", "LOCALAPPDATA", "PATH", "SystemRoot", "TEMP", "TMP", "USERPROFILE"
            ]
        );
        let want = [
            r"APPDATA=C:\W\run\S\home\AppData\Roaming",
            r"JAVA_HOME=C:\J",
            concat!(
                "JAVA_TOOL_OPTIONS=-XX:-UsePerfData -XX:+DisableAttachMechanism ",
                r#"-Djava.io.tmpdir="C:\W\run\S\tmp" -Duser.home="C:\W\run\S\home" "#,
                "-Dfile.encoding=UTF-8 -Dsun.jnu.encoding=UTF-8"
            ),
            r"LIBBLURAY_CACHE_ROOT=C:\W\run\S\cache",
            r"LIBBLURAY_CP=C:\P\java\",
            r"LIBBLURAY_PERSISTENT_ROOT=C:\W\run\S\persist",
            r"LOCALAPPDATA=C:\W\run\S\home\AppData\Local",
            r"PATH=C:\P;C:\J\bin;C:\J\bin\server;C:\R\System32",
            r"SystemRoot=C:\R",
            r"TEMP=C:\W\run\S\tmp",
            r"TMP=C:\W\run\S\tmp",
            r"USERPROFILE=C:\W\run\S\home",
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn a_session_with_a_space_is_kept_whole_in_the_options() {
        let b = block(&req(r"C:\W x\run\S")).unwrap();
        let got = entries(&b);
        assert!(got[2].contains(r#"-Djava.io.tmpdir="C:\W x\run\S\tmp" -Duser.home="C:\W x\run\S\home" -D"#));
    }

    #[test]
    fn the_options_are_refused_past_a_thousand_bytes() {
        let prefix = "JAVA_TOOL_OPTIONS=".len();
        let options_len = |session: &str| entries(&block(&req(session)).unwrap())[2].len() - prefix;
        // Each character of the session is in the options twice.
        let fixed = options_len("x") - 2;
        let longest = (1000 - fixed) / 2;
        let ok = "a".repeat(longest);
        assert!(options_len(&ok) <= 1000 && options_len(&ok) >= 999);
        assert_eq!(block(&req(&format!("{ok}a"))).unwrap_err(), Reason::Length);
    }

    #[test]
    fn a_double_quote_in_any_path_is_refused() {
        for i in 0..4 {
            let mut r = req(r"C:\S");
            let bad = r#"C:\a"b"#.to_string();
            match i {
                0 => r.session = bad,
                1 => r.programs = bad,
                2 => r.java_home = bad,
                _ => r.system_root = bad,
            }
            assert_eq!(block(&r).unwrap_err(), Reason::Character);
        }
    }

    #[test]
    fn a_block_over_its_limit_is_refused() {
        let mut r = req(r"C:\S");
        r.java_home = format!(r"C:\{}", "j".repeat(70_000));
        assert_eq!(block(&r).unwrap_err(), Reason::Length);
    }

    fn cl(program: &str, rest: &[&str]) -> String {
        let rest: Vec<String> = rest.iter().map(|s| s.to_string()).collect();
        let v = command_line(program, &rest);
        assert_eq!(v.last(), Some(&0));
        String::from_utf16(&v[..v.len() - 1]).unwrap()
    }

    #[test]
    fn the_command_line_quotes_as_the_reader_expects() {
        assert_eq!(cl(r"C:\p\x.exe", &[]), r"C:\p\x.exe");
        assert_eq!(cl(r"C:\p x\y.exe", &["plain", "a b", "c\"d", "e f\\", "e\\", "", "g\th", "i\\\"j k"]),
            r#""C:\p x\y.exe" plain "a b" "c\"d" "e f\\" e\ "" "g	h" "i\\\"j k""#);
        assert_eq!(cl("p.exe", &["x\"", "\\\\\"", "a\\b c"]), r#"p.exe "x\"" "\\\\\"" "a\b c""#);
    }

    #[test]
    fn the_command_line_is_utf16_with_one_terminating_zero() {
        assert_eq!(command_line("p", &["q".to_string()]), [w("p q"), vec![0]].concat());
    }
}
