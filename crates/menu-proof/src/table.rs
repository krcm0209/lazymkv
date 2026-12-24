//! The table's command line, its values and the one function everything it prints or writes goes through.
//!
//! ```text
//! lazymkv-menu-table containment --launcher EXE --programs DIR --work DIR --java-home DIR --test-builds DIR
//!                                --out DIR [--values FILE] [--station MODE] [--require-all | --may-skip ID,ID,...]
//! lazymkv-menu-table java        --launcher EXE --programs DIR --work DIR --java-home DIR
//!                                --out DIR [--values FILE] [--station MODE] [--require-all | --may-skip ID,ID,...]
//! lazymkv-menu-table try         --launcher EXE --programs DIR --work DIR --java-home DIR [--station MODE]
//! lazymkv-menu-table judge       containment|java RAW_FILE [--require-all | --may-skip ID,ID,...]
//! ```
//!
//! A row is skipped when this machine lacks something it names; its line says what (`got=skip/<what>,...`). A skipped
//! row fails the table unless `--may-skip` lists its id, so that a row nobody expected to skip cannot go unseen.
//! `--require-all` lets no row skip and refuses a table started with raised rights. An id that is no row's of the
//! table, or the same id twice, is a usage mistake.
//!
//! `--station` says which way every launch must come to its window station; MODE is one of three words:
//!
//! - `new`: at least one launch made its station, none joined one, and none ran without saying which (`station_none`).
//! - `joined`: the same the other way round: at least one launch joined the sign-in's station, which another program
//!   holds, and none made one.
//! - `held`: as `joined`, with the table itself holding the station, as a Chromium-based program does, from before the
//!   first launch until after the last; and a station the table made gained two entries at most in its access list. A
//!   station that cannot be held stops the run before anything is launched (exit 2).
//!
//! A table whose launches do not fit its mode exits 1. The try prints its launch's station word and judges nothing by
//! it. `judge` reads the mode from the raw file.
//!
//! A usage mistake prints one line that names no path and no value, and exits 2.
//!
//! The values: the paths of the command line (`@work@`, `@programs@`, `@java_home@`, `@test_builds@`, `@launcher@`,
//! `@out@`, `@work_parent@`, the work folder's parent, and `@work_second@`, a folder beside the work folder with its
//! name and `-second`, which the containment table makes and removes); the user's own, from the table's environment
//! (`@user_profile@`, `@user_name@`, `@computer_name@`, `@local_app_data@`, `@user_temp@`); Windows' own, from the
//! environment (`@system@`, `@system_drive@`, `@program_files@`, `@program_data@`, and `@system_unc@`, Windows' folder
//! through the administrative share of `localhost`); the values file's (`engine_dir`, `makemkv_dir`, `outside_host`,
//! `machine_name`, `outside_port`, `desktop`); and what the conductor works out (`@commit_floor@`, `@short_name@`).
//!
//! Redaction: every value of the command line's paths, of the user's environment and of the values file's four
//! names is replaced by its `@key@` wherever it appears (ASCII case ignored, longest first), and so are the forms a
//! program may print it in (spaces and percent signs as `%20` and `%25`, a character outside ASCII as `?` or as the
//! replacement character). Windows' own folders, the port, the desktop flag and the worked-out numbers are not
//! private and are left as they are. A private value shorter than 3 characters is refused (it cannot be replaced
//! without spoiling every line), as is a values file that is not well formed; neither line names the value.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use crate::judge::{Mode, Skips, Table};
use crate::rows::keys_in;

pub(crate) const USAGE: &str = concat!(
    "usage: lazymkv-menu-table containment|java|try --launcher EXE --programs DIR --work DIR --java-home DIR ",
    "[--test-builds DIR] [--out DIR] [--values FILE] [--station new|joined|held] ",
    "[--require-all | --may-skip ID,ID,...] | ",
    "judge containment|java RAW_FILE [--require-all | --may-skip ID,ID,...]"
);

/// What the command line asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Run(Run),
    Try(Run),
    Judge(Table, PathBuf, Skips),
}

/// A table's (or the try's) folders and switches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Run {
    pub table: Option<Table>,
    pub launcher: String,
    pub programs: String,
    pub work: String,
    pub java_home: String,
    pub test_builds: Option<String>,
    pub out: Option<String>,
    pub values: Option<String>,
    pub station: Option<Mode>,
    pub skips: Skips,
}

/// A path as given, without the separators at its end (a drive's root keeps its own).
fn trimmed(p: &str) -> String {
    let t = p.trim_end_matches(['\\', '/']);
    if t.len() == 2 && t.ends_with(':') {
        format!("{t}\\")
    } else {
        t.to_string()
    }
}

/// A path that starts at a drive's root (`X:\`), the only form the launcher takes.
pub(crate) fn drive_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

/// Characters `cmd` acts on inside an argument (`&` `^` `%` `!` `"`): the work folder reaches `cmd /c mklink /J` as
/// an argument when the table makes its junction, so a work folder holding one is refused rather than quoted.
const CMD_SPECIAL: [char; 5] = ['&', '^', '%', '!', '"'];

/// The ids of `--may-skip`: at least one, each a row's of `table`, none twice.
fn ids(table: Table, list: &str) -> Result<Vec<String>, ()> {
    let rows = table.rows();
    let mut ids: Vec<String> = Vec::new();
    for id in list.split(',') {
        if !rows.iter().any(|r| r.id == id) || ids.iter().any(|i| i == id) {
            return Err(());
        }
        ids.push(id.to_string());
    }
    Ok(ids)
}

/// Reads the command line (without the program's own name); Err for a usage mistake.
pub(crate) fn parse(args: &[OsString]) -> Result<Command, ()> {
    let args: Vec<&str> = args.iter().map(|a| a.to_str().ok_or(())).collect::<Result<_, _>>()?;
    let (first, rest) = args.split_first().ok_or(())?;
    let table = match *first {
        "containment" => Some(Table::Containment),
        "java" => Some(Table::Java),
        "try" => None,
        "judge" => {
            let (word, file, more) = match rest {
                [word, file, more @ ..] => (*word, *file, more),
                _ => return Err(()),
            };
            let table = match word {
                "containment" => Table::Containment,
                "java" => Table::Java,
                _ => return Err(()),
            };
            let skips = match more {
                [] => Skips::default(),
                ["--require-all"] => Skips::RequireAll,
                ["--may-skip", list] => Skips::May(ids(table, list)?),
                _ => return Err(()),
            };
            return Ok(Command::Judge(table, PathBuf::from(file), skips));
        }
        _ => return Err(()),
    };
    let mut seen: BTreeMap<&str, String> = BTreeMap::new();
    let mut skips = None;
    let mut i = 0;
    while i < rest.len() {
        let name = rest[i];
        if let (Some(t), "--require-all" | "--may-skip") = (table, name) {
            // one of the two, once
            if skips.is_some() {
                return Err(());
            }
            if name == "--require-all" {
                skips = Some(Skips::RequireAll);
                i += 1;
            } else {
                skips = Some(Skips::May(ids(t, rest.get(i + 1).ok_or(())?)?));
                i += 2;
            }
            continue;
        }
        let allowed: &[&str] = match table {
            Some(Table::Containment) => {
                &[
                    "--launcher", "--programs", "--work", "--java-home", "--test-builds", "--out", "--values",
                    "--station",
                ]
            }
            Some(Table::Java) => {
                &["--launcher", "--programs", "--work", "--java-home", "--out", "--values", "--station"]
            }
            None => &["--launcher", "--programs", "--work", "--java-home", "--station"],
        };
        let value = rest.get(i + 1).ok_or(())?;
        if !allowed.contains(&name) || value.is_empty() || seen.insert(name, value.to_string()).is_some() {
            return Err(());
        }
        i += 2;
    }
    let mut take = |k: &str| seen.remove(k);
    let need = |v: Option<String>| v.ok_or(());
    let run = Run {
        table,
        launcher: need(take("--launcher"))?,
        programs: trimmed(&need(take("--programs"))?),
        work: trimmed(&need(take("--work"))?),
        java_home: trimmed(&need(take("--java-home"))?),
        test_builds: take("--test-builds").map(|p| trimmed(&p)),
        out: take("--out").map(|p| trimmed(&p)),
        values: take("--values"),
        station: match take("--station") {
            Some(word) => Some(Mode::ALL.into_iter().find(|m| m.word() == word).ok_or(())?),
            None => None,
        },
        skips: skips.unwrap_or_default(),
    };
    let paths = [Some(&run.launcher), Some(&run.programs), Some(&run.work), Some(&run.java_home)];
    let more = [run.test_builds.as_ref(), run.out.as_ref()];
    if !paths.iter().chain(more.iter()).flatten().all(|p| drive_absolute(p)) {
        return Err(());
    }
    if run.work.contains(CMD_SPECIAL) {
        return Err(());
    }
    match table {
        None => Ok(Command::Try(run)),
        Some(t) => {
            if run.out.is_none() || (t == Table::Containment && run.test_builds.is_none()) {
                return Err(());
            }
            Ok(Command::Run(run))
        }
    }
}

/// The values file's keys: the four private names, the port and the desktop flag.
const FILE_NAMES: [&str; 4] = ["engine_dir", "makemkv_dir", "outside_host", "machine_name"];

/// Every value a row can name, and which of them are private.
#[derive(Clone, Debug, Default)]
pub(crate) struct Values {
    map: BTreeMap<String, String>,
    private: Vec<(String, String)>,
    pub desktop: bool,
    /// The table's own token is raised (or its elevation could not be read).
    pub raised: bool,
}

impl Values {
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(String::as_str)
    }

    /// A value that is not private (Windows' own, a number the conductor worked out).
    pub(crate) fn set(&mut self, key: &str, value: String) {
        self.map.insert(key.to_string(), value);
    }

    /// Another spelling of a private value already set (its 8.3 short form): redacted as the same key.
    pub(crate) fn alias(&mut self, key: &str, form: String) {
        if self.map.contains_key(key) && !form.is_empty() {
            self.private.push((key.to_string(), form));
        }
    }

    /// The private values (key, value), for finding their other spellings.
    pub(crate) fn private(&self) -> Vec<(String, String)> {
        self.private.clone()
    }

    fn set_private(&mut self, key: &str, value: String) {
        self.private.push((key.to_string(), value.clone()));
        self.map.insert(key.to_string(), value);
    }

    /// `text` with every `@key@` filled in; None when a key has no value.
    pub(crate) fn fill(&self, text: &str) -> Option<String> {
        let mut out = text.to_string();
        for k in keys_in(text) {
            out = out.replace(&format!("@{k}@"), self.get(&k)?);
        }
        Some(out)
    }

    pub(crate) fn redactor(&self) -> Redactor {
        Redactor::new(&self.private)
    }
}

/// Where a usage mistake of the values stops the table: its line, naming no value.
pub(crate) type Refused = String;

/// The values of a table run: `paths` from its command line (key, path), `env` the environment's lookup, `file` the
/// values file's text.
pub(crate) fn values(
    paths: &[(&str, &str)],
    env: &dyn Fn(&str) -> Option<String>,
    file: Option<&str>,
) -> Result<Values, Refused> {
    let mut v = Values::default();
    let is_root = |p: &str| p.len() == 3 && p.as_bytes()[1] == b':' && p.ends_with('\\');
    let path = |v: &mut Values, key: &str, p: &str| {
        if is_root(p) {
            v.set(key, p.to_string());
        } else {
            v.set_private(key, p.to_string());
        }
    };
    for (key, p) in paths {
        path(&mut v, key, p);
    }
    if let Some(work) = v.get("work").map(str::to_string) {
        if let Some((parent, _)) = work.rsplit_once('\\') {
            path(&mut v, "work_parent", &trimmed(parent));
        }
        if !is_root(&work) {
            v.set_private("work_second", format!("{work}-second"));
        }
    }
    for (name, key) in [
        ("USERPROFILE", "user_profile"),
        ("USERNAME", "user_name"),
        ("COMPUTERNAME", "computer_name"),
        ("LOCALAPPDATA", "local_app_data"),
        ("TEMP", "user_temp"),
    ] {
        if let Some(value) = env(name).filter(|x| !x.is_empty()) {
            if value.chars().count() < 3 {
                let why = "a value of the environment is shorter than 3 characters";
                return Err(format!("lazymkv-menu-table: {why}: {key}"));
            }
            v.set_private(key, trimmed(&value));
        }
    }
    for (name, key) in [
        ("SystemRoot", "system"),
        ("SystemDrive", "system_drive"),
        ("ProgramFiles", "program_files"),
        ("ProgramData", "program_data"),
    ] {
        if let Some(value) = env(name).filter(|x| !x.is_empty()) {
            v.set(key, if key == "system_drive" { value } else { trimmed(&value) });
        }
    }
    if let Some(system) = v.get("system").map(str::to_string) {
        let b = system.as_bytes();
        if b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' {
            v.set("system_unc", format!(r"\\localhost\{}${}", &system[..1], &system[2..]));
        }
    }
    if let Some(text) = file {
        read_file(&mut v, text)?;
    }
    Ok(v)
}

/// The values file: `key=value` lines; empty lines and lines starting `#` are skipped.
fn read_file(v: &mut Values, text: &str) -> Result<(), Refused> {
    let mut seen = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: &str| format!("lazymkv-menu-table: the values file's line {}: {why}", i + 1);
        let (key, value) = line.split_once('=').ok_or_else(|| bad("not key=value"))?;
        let known = FILE_NAMES.contains(&key) || key == "outside_port" || key == "desktop";
        if !known {
            return Err(bad("unknown key"));
        }
        if seen.contains(&key) {
            return Err(bad("a key given twice"));
        }
        seen.push(key);
        match key {
            "desktop" => match value {
                "0" => v.desktop = false,
                "1" => v.desktop = true,
                _ => return Err(bad("desktop is 0 or 1")),
            },
            "outside_port" => {
                let ok = !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && value.parse::<u32>().is_ok_and(|p| (1..=65535).contains(&p));
                if !ok {
                    return Err(bad("outside_port is a number from 1 to 65535"));
                }
                v.set(key, value.to_string());
            }
            _ => {
                if value.chars().count() < 3 {
                    return Err(bad("a value shorter than 3 characters"));
                }
                if value.chars().any(char::is_control) {
                    return Err(bad("a control character"));
                }
                v.set_private(key, trimmed(value));
            }
        }
    }
    Ok(())
}

/// Replaces private values by their `@key@`.
///
/// Each value is matched in its own spelling, with `/` for every `\` (a `file:/` URL), with `%20` and `%25` for a
/// space and a percent sign, with a character outside ASCII as `?` or U+FFFD, and every combination of these; the
/// conductor adds each path's 8.3 short form as another value of the same key. Known limits: case is folded for
/// ASCII letters only (a value whose non-ASCII letters a program prints in another case is not found); and a
/// private value equal to a word of the line format (three characters or more, say a user named `probe`) is replaced
/// inside the format's own words. Most such words are ones a verdict needs, so their loss turns it toward FAIL; but a
/// few keys fail a row by being there (`floor`, `tree`, `program_rc`, `ran`), so a user or a machine named like one
/// of them can turn a verdict toward PASS. The account a table is run with must not have such a name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Redactor {
    /// (form of a value, its placeholder), the longest form first.
    pairs: Vec<(String, String)>,
}

impl Redactor {
    pub(crate) fn new(private: &[(String, String)]) -> Redactor {
        let mut pairs: Vec<(String, String)> = Vec::new();
        for (key, value) in private {
            let slashed = value.replace('\\', "/");
            let encode = |v: &str| v.replace('%', "%25").replace(' ', "%20");
            for base in [value.clone(), encode(value), slashed.clone(), encode(&slashed)] {
                let fffd: String = base.chars().map(|c| if c.is_ascii() { c } else { '\u{fffd}' }).collect();
                let qmark: String = base.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect();
                for form in [base.clone(), fffd, qmark] {
                    if !form.is_empty() && !pairs.iter().any(|(f, _)| f.eq_ignore_ascii_case(&form)) {
                        pairs.push((form, format!("@{key}@")));
                    }
                }
            }
        }
        pairs.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        Redactor { pairs }
    }

    /// `text` with every form of every private value replaced by its placeholder, the longest first at each place.
    pub(crate) fn redact(&self, text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        'outer: while i < text.len() {
            for (form, key) in &self.pairs {
                let f = form.as_bytes();
                if bytes.len() - i >= f.len() && bytes[i..i + f.len()].eq_ignore_ascii_case(f) {
                    out.push_str(key);
                    i += f.len();
                    continue 'outer;
                }
            }
            // `i` is always on a character's start: a form starts with a whole character, so a match ends on one.
            let c = text[i..].chars().next().unwrap_or('\u{fffd}');
            out.push(c);
            i += c.len_utf8();
        }
        out
    }
}

/// The table's whole program.
pub(crate) fn main(args: Vec<OsString>, out: &mut dyn Write) -> i32 {
    let command = match parse(&args) {
        Ok(c) => c,
        Err(()) => {
            let _ = writeln!(out, "{USAGE}");
            return 2;
        }
    };
    match command {
        Command::Judge(table, file, skips) => crate::conduct::judge_file(table, &file, &skips, out),
        Command::Try(run) => crate::conduct::try_once(&run, out),
        Command::Run(run) => crate::conduct::table(&run, out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    /// A drive's name, built here so that no source line holds one.
    fn drive() -> String {
        format!("{}:", char::from(b'A' + 16))
    }

    /// `text` with the made-up drive in place of `@d@`.
    fn on(text: &str) -> String {
        text.replace("@d@", &drive())
    }

    fn with(first: &str, more: &[&str]) -> Vec<OsString> {
        let folders =
            ["--launcher", r"@d@\p\l.exe", "--programs", r"@d@\p", "--work", r"@d@\w", "--java-home", r"@d@\j"];
        let mut v = vec![first.to_string()];
        v.extend(folders.iter().chain(more).map(|a| on(a)));
        v.into_iter().map(OsString::from).collect()
    }

    #[test]
    fn the_four_forms_and_their_mistakes() {
        let full = with("containment", &["--test-builds", r"@d@\t\", "--out", r"@d@\o", "--require-all"]);
        let Ok(Command::Run(r)) = parse(&full) else { panic!() };
        assert_eq!(r.table, Some(Table::Containment));
        assert_eq!((r.test_builds, r.skips), (Some(on(r"@d@\t")), Skips::RequireAll));
        assert!(parse(&with("containment", &["--out", r"@d@\o"])).is_err(), "no test builds");
        assert!(matches!(parse(&with("java", &["--out", r"@d@\o"])), Ok(Command::Run(_))));
        assert!(parse(&with("java", &["--out", r"@d@\o", "--test-builds", r"@d@\t"])).is_err());
        assert!(parse(&with("java", &[])).is_err(), "no out");
        assert!(matches!(parse(&with("try", &[])), Ok(Command::Try(_))));
        assert!(parse(&with("try", &["--require-all"])).is_err());
        assert!(parse(&with("try", &["--work", r"@d@\x"])).is_err(), "twice");
        assert!(parse(&with("try", &["--other", "x"])).is_err());
        assert!(parse(&with("try", &["--values"])).is_err());
        let judge = parse(&os(&["judge", "java", "raw.txt"]));
        assert_eq!(judge, Ok(Command::Judge(Table::Java, PathBuf::from("raw.txt"), Skips::default())));
        assert!(parse(&os(&["judge", "other", "raw.txt"])).is_err());
        assert!(parse(&os(&["judge", "java"])).is_err());
        assert!(parse(&os(&[])).is_err());
        assert!(parse(&os(&["nothing"])).is_err());
        let Ok(Command::Try(r)) = parse(&with("try", &[])) else { panic!() };
        assert_eq!(r.work, on(r"@d@\w"));
        let mut out = Vec::new();
        assert_eq!(main(os(&["nothing", r"\top\secret"]), &mut out), 2);
        assert_eq!(String::from_utf8(out).unwrap(), format!("{USAGE}\n"));
    }

    #[test]
    fn the_rows_that_may_skip_are_named_once_and_are_the_tables_own() {
        let run = |first: &str, more: &[&str]| {
            let mut all = vec!["--out", r"@d@\o"];
            if first == "containment" {
                all.extend(["--test-builds", r"@d@\t"]);
            }
            all.extend(more);
            match parse(&with(first, &all)) {
                Ok(Command::Run(r)) => Some(r.skips),
                _ => None,
            }
        };
        let may = |ids: &[&str]| Some(Skips::May(ids.iter().map(|i| i.to_string()).collect()));
        assert_eq!(run("containment", &[]), may(&[]));
        assert_eq!(run("containment", &["--may-skip", "clip,net.gateway"]), may(&["clip", "net.gateway"]));
        assert_eq!(run("java", &["--may-skip", "read.engine_dir"]), may(&["read.engine_dir"]));
        for bad in ["nothing", "clip,nothing", "", "clip,", ",clip", "clip, screen", "clip,clip", "Clip"] {
            assert_eq!(run("containment", &["--may-skip", bad]), None, "{bad:?}");
        }
        assert_eq!(run("java", &["--may-skip", "clip"]), None, "the other table's row");
        assert_eq!(run("containment", &["--may-skip"]), None);
        assert_eq!(run("containment", &["--may-skip", "clip", "--may-skip", "screen"]), None);
        assert_eq!(run("containment", &["--may-skip", "clip", "--require-all"]), None);
        assert_eq!(run("containment", &["--require-all", "--may-skip", "clip"]), None);
        assert!(parse(&with("try", &["--may-skip", "clip"])).is_err());
        let judge = |more: &[&str]| match parse(&os(&[&["judge", "containment", "raw.txt"], more].concat())) {
            Ok(Command::Judge(_, _, skips)) => Some(skips),
            _ => None,
        };
        assert_eq!(judge(&["--may-skip", "clip"]), may(&["clip"]));
        assert_eq!(judge(&["--require-all"]), Some(Skips::RequireAll));
        assert_eq!(judge(&["--may-skip", "nothing"]), None);
        assert_eq!(judge(&["--require-all", "--require-all"]), None);
        // the refusal is the usage line and exit code 2
        let mut out = Vec::new();
        assert_eq!(main(os(&["judge", "java", "raw.txt", "--may-skip", "nothing"]), &mut out), 2);
        assert_eq!(String::from_utf8(out).unwrap(), format!("{USAGE}\n"));
    }

    #[test]
    fn the_station_option_is_one_of_three_words_given_once_and_not_for_judge() {
        let base = |first: &str| match first {
            "containment" => vec!["--out", r"@d@\o", "--test-builds", r"@d@\t"],
            "java" => vec!["--out", r"@d@\o"],
            _ => Vec::new(),
        };
        for first in ["containment", "java", "try"] {
            let mode = |more: &[&str]| match parse(&with(first, &[base(first), more.to_vec()].concat())) {
                Ok(Command::Run(r) | Command::Try(r)) => Ok(r.station),
                _ => Err(()),
            };
            assert_eq!(mode(&[]), Ok(None), "{first}");
            for (word, want) in [("new", Mode::New), ("joined", Mode::Joined), ("held", Mode::Held)] {
                assert_eq!(mode(&["--station", word]), Ok(Some(want)), "{first} {word}");
            }
            for bad in ["", "New", "none", "held,new"] {
                assert_eq!(mode(&["--station", bad]), Err(()), "{first} {bad:?}");
            }
            assert_eq!(mode(&["--station"]), Err(()), "{first}");
            assert_eq!(mode(&["--station", "new", "--station", "new"]), Err(()), "{first}");
        }
        assert!(parse(&os(&["judge", "java", "raw.txt", "--station", "new"])).is_err());
        assert!(parse(&os(&["judge", "java", "raw.txt", "--require-all", "--station", "new"])).is_err());
    }

    #[test]
    fn every_path_of_the_command_line_starts_at_a_drive_and_the_work_folder_holds_nothing_cmd_acts_on() {
        let swap = |name: &str, value: &str| {
            let args = with("java", &["--out", r"@d@\o"]);
            let mut v: Vec<String> = args.iter().map(|a| a.to_string_lossy().into()).collect();
            let i = v.iter().position(|a| a == name).unwrap();
            v[i + 1] = on(value);
            parse(&v.into_iter().map(OsString::from).collect::<Vec<_>>())
        };
        assert!(swap("--work", r"@d@\w2").is_ok());
        for name in ["--launcher", "--programs", "--work", "--java-home", "--out"] {
            for bad in [r"rel\w", r"\top\w", r"@d@w", "@d@/w"] {
                assert!(swap(name, bad).is_err(), "{name} {bad}");
            }
        }
        for c in ["&", "^", "%", "!", "\""] {
            assert!(swap("--work", &format!(r"@d@\w{c}x")).is_err(), "{c}");
            assert!(swap("--programs", &format!(r"@d@\p{c}x")).is_ok(), "{c}");
        }
    }

    /// The environment of a made-up account.
    fn env(k: &str) -> Option<String> {
        let d = drive();
        let v = match k {
            "USERPROFILE" => format!(r"{d}\Users\user one"),
            "USERNAME" => "user one".into(),
            "COMPUTERNAME" => "machine-x".into(),
            "LOCALAPPDATA" => format!(r"{d}\Users\user one\AppData\Local"),
            "TEMP" => format!(r"{d}\Users\user one\AppData\Local\Temp"),
            "SystemRoot" => format!(r"{d}\Windows"),
            "SystemDrive" => d,
            "ProgramFiles" => format!(r"{d}\Program Files"),
            _ => return None,
        };
        Some(v)
    }

    fn made(file: Option<&str>) -> Result<Values, Refused> {
        let d = drive();
        let work = format!(r"{d}\Users\user one\AppData\Local\lm\lazymkv proof");
        let root = format!("{d}\\");
        values(&[("work", &work), ("programs", r"\top\lazymkv-proof"), ("java_home", &root)], &env, file)
    }

    #[test]
    fn the_values_are_filled_in_and_a_missing_one_says_so() {
        let file = "engine_dir=\\top\\eng\nmachine_name=machine-x\n# a note\n\noutside_port=53\ndesktop=1\n";
        let v = made(Some(file)).unwrap();
        assert_eq!(v.fill(r"@work@\run\a").unwrap(), on(r"@d@\Users\user one\AppData\Local\lm\lazymkv proof\run\a"));
        assert_eq!(v.fill("@work_parent@").unwrap(), on(r"@d@\Users\user one\AppData\Local\lm"));
        let second = on(r"@d@\Users\user one\AppData\Local\lm\lazymkv proof-second");
        assert_eq!(v.fill("@work_second@").unwrap(), second);
        assert_eq!(v.redactor().redact(&format!(r"{second}\run")), r"@work_second@\run");
        // a drive's root has no folder beside it
        let root = values(&[("work", &format!("{}\\", drive()))], &|_| None, None).unwrap();
        assert_eq!(root.get("work_second"), None);
        let unc = format!(r"\\localhost\{}$\Windows\win.ini", &drive()[..1]);
        assert_eq!(v.fill(r"@system_unc@\win.ini").unwrap(), unc);
        assert_eq!(v.fill(r"\\.\@system_drive@").unwrap(), format!(r"\\.\{}", drive()));
        assert_eq!(v.fill("@outside_port@").unwrap(), "53");
        assert!(v.desktop);
        assert_eq!(v.fill("@makemkv_dir@"), None);
        assert_eq!(v.fill("@program_data@"), None);
    }

    #[test]
    fn a_values_file_that_is_not_well_formed_is_refused_without_its_value() {
        for (text, why) in [
            ("engine_dir=\\t", "shorter"),
            ("secret_key=\\top\\x", "unknown"),
            ("engine_dir", "key=value"),
            ("engine_dir=\\top\\a\nengine_dir=\\top\\b", "twice"),
            ("outside_port=0", "65535"),
            ("outside_port=5x", "65535"),
            ("desktop=yes", "0 or 1"),
        ] {
            let e = made(Some(text)).unwrap_err();
            assert!(e.contains(why), "{text:?}: {e}");
            assert!(!e.contains("\\top") && !e.contains("\\t"), "{e}");
        }
        let short = |k: &str| if k == "USERNAME" { Some("ab".to_string()) } else { None };
        let e = values(&[], &short, None).unwrap_err();
        assert!(e.ends_with("user_name") && !e.contains("ab "), "{e}");
    }

    #[test]
    fn redaction_replaces_a_value_inside_a_longer_path_whatever_its_case() {
        let r = made(None).unwrap().redactor();
        assert_eq!(r.redact(&on(r"@d@\USERS\USER ONE\appdata\local\LM\Lazymkv Proof\run\a\s1")), r"@work@\run\a\s1");
        assert_eq!(r.redact(&on(r"dir=@d@\Users\user one\Documents")), r"dir=@user_profile@\Documents");
        assert_eq!(r.redact("hello User One, on MACHINE-X"), "hello @user_name@, on @computer_name@");
        // Windows' own folders and a drive's root are not private
        let public = on(r"@d@\Windows\System32\cmd.exe @d@\");
        assert_eq!(r.redact(&public), public);
    }

    #[test]
    fn redaction_takes_the_longer_of_two_values_where_one_holds_the_other() {
        let r = made(None).unwrap().redactor();
        assert_eq!(r.redact(&on(r"@d@\Users\user one\AppData\Local\Temp\x")), r"@user_temp@\x");
        assert_eq!(r.redact(&on(r"@d@\Users\user one\AppData\Local\y")), r"@local_app_data@\y");
        assert_eq!(r.redact(&on(r"@d@\Users\user one\AppData\Local\lm\y")), r"@work_parent@\y");
        assert_eq!(r.redact(&on(r"@d@\Users\user one\y")), r"@user_profile@\y");
    }

    #[test]
    fn redaction_reaches_a_probes_line_and_a_java_line_that_encodes_spaces() {
        let r = made(Some("outside_host=192.0.2.77\nmachine_name=machine-x")).unwrap().redactor();
        assert_eq!(r.redact("PROBE resolve ok 0 n=1 host=192.0.2.77"), "PROBE resolve ok 0 n=1 host=@outside_host@");
        let java = on(r"JPROBE hello ok - tmp=@d@\Users\user%20one\AppData\Local\lm\lazymkv%20proof\run\j\s01\tmp");
        assert_eq!(r.redact(&java), r"JPROBE hello ok - tmp=@work@\run\j\s01\tmp");
        assert_eq!(r.redact("nothing private 53 here"), "nothing private 53 here");
    }

    #[test]
    fn redaction_reaches_a_path_written_with_forward_slashes_and_its_short_form() {
        let mut v = made(None).unwrap();
        v.alias("work", on(r"@d@\Users\USERON~1\AppData\Local\lm\LAZYMK~1"));
        let r = v.redactor();
        let url = on("file:/@d@/Users/user%20one/AppData/Local/lm/lazymkv%20proof/run/j/s01/x.jar");
        assert_eq!(r.redact(&url), "file:/@work@/run/j/s01/x.jar");
        assert_eq!(r.redact(&on("@d@/Users/user one/Documents")), "@user_profile@/Documents");
        assert_eq!(r.redact(&on(r"@d@\Users\USERON~1\AppData\Local\lm\LAZYMK~1\run")), r"@work@\run");
        assert_eq!(r.redact(&on("@d@/users/useron~1/appdata/local/lm/lazymk~1/run")), "@work@/run");
    }

    #[test]
    fn redaction_reaches_a_value_outside_ascii_as_a_program_may_print_it() {
        let v = values(&[("work", "\\top\\caf\u{e9}\\w")], &|_| None, None).unwrap();
        let r = v.redactor();
        assert_eq!(r.redact("\\TOP\\caf\u{e9}\\w\\x"), r"@work@\x");
        assert_eq!(r.redact("\\top\\caf\u{fffd}\\w\\x"), r"@work@\x");
        assert_eq!(r.redact(r"\top\caf?\w\x"), r"@work@\x");
        assert_eq!(r.redact("caf\u{e9} \u{fffd}"), "caf\u{e9} \u{fffd}");
    }
}
