//! The built probe, started as a program: its line, its exit code, and nothing on standard error. On Windows the verbs
//! that need nothing of the machine are tried for real, uncontained, each in a folder of its own under the system's
//! temporary folder (removed after). No test opens a network connection, starts a server or writes the registry.

use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROBE: &str = env!("CARGO_BIN_EXE_lazymkv-menu-probe");

/// Starts the probe with `args` in `cwd` (when given), standard input empty.
fn run_in(cwd: Option<&Path>, args: &[&str]) -> Output {
    let mut c = Command::new(PROBE);
    c.args(args).stdin(Stdio::null());
    if let Some(dir) = cwd {
        c.current_dir(dir);
    }
    c.output().expect("the probe could not be started")
}

/// The probe's exit code and standard output; standard error must be empty.
fn probe_in(cwd: Option<&Path>, args: &[&str]) -> (i32, String) {
    let out = run_in(cwd, args);
    assert!(out.stderr.is_empty(), "{args:?} wrote to standard error");
    (out.status.code().expect("the probe ended without a code"), String::from_utf8(out.stdout).unwrap())
}

fn probe(args: &[&str]) -> (i32, String) {
    probe_in(None, args)
}

#[test]
fn the_program_answers_a_usage_mistake_with_its_own_line() {
    assert_eq!(probe(&[]), (2, "PROBE ? usage 0\n".into()));
    assert_eq!(probe(&["nothing"]), (2, "PROBE ? usage 0\n".into()));
    assert_eq!(probe(&["mkdeep", "d", "0"]), (2, "PROBE mkdeep usage 0\n".into()));
    assert_eq!(probe(&["com", "other"]), (2, "PROBE com usage 0\n".into()));
}

#[test]
fn the_program_echoes_its_arguments_whole() {
    assert_eq!(probe(&["echo", "a b", "c\"d", "e\\", ""]), (0, "a b\nc\"d\ne\\\n\n".into()));
}

#[cfg(not(windows))]
#[test]
fn elsewhere_the_program_says_not_windows() {
    assert_eq!(probe(&["token"]), (4, "PROBE token error 0 q=not_windows\n".into()));
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Instant;

    static NEXT: AtomicU32 = AtomicU32::new(0);

    /// A fresh folder of its own under the system's temporary folder, spelled as Windows names it, removed with
    /// everything in it when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Scratch {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let base = std::env::temp_dir().join(format!("lazymkv-menu-probe-{}-{n}-{test}", std::process::id()));
            std::fs::create_dir(&base).expect("the test's folder could not be made");
            let real = std::fs::canonicalize(&base).expect("the test's folder could not be read back");
            let text = real.to_str().expect("the temporary folder is not Unicode").to_string();
            Scratch(PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text)))
        }

        fn at(&self, rel: &str) -> PathBuf {
            self.0.join(rel)
        }

        fn text(&self, rel: &str) -> String {
            let p = if rel.is_empty() { self.0.clone() } else { self.at(rel) };
            p.to_str().unwrap().to_string()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The value of `key=` in a line.
    fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
        line.split_whitespace().find_map(|w| w.strip_prefix(key)?.strip_prefix('='))
    }

    #[test]
    fn read_opens_a_file_and_tells_a_folder_from_a_refusal() {
        let s = Scratch::new("read");
        std::fs::write(s.at("a.txt"), b"x").unwrap();
        std::fs::write(s.at("empty.txt"), b"").unwrap();
        std::fs::create_dir(s.at("sub")).unwrap();
        assert_eq!(probe(&["read", &s.text("a.txt")]), (0, "PROBE read ok 0\n".into()));
        assert_eq!(probe(&["read", &s.text("empty.txt")]), (0, "PROBE read ok 0\n".into()));
        assert_eq!(probe(&["read", &s.text("none.txt")]), (4, "PROBE read error 2\n".into()));
        assert_eq!(probe(&["read", &s.text("sub")]), (4, "PROBE read error 267\n".into()));
        assert_eq!(probe_in(Some(&s.0), &["read", "a.txt"]), (0, "PROBE read ok 0\n".into()));
    }

    #[test]
    fn list_counts_the_entries_but_the_two_dots() {
        let s = Scratch::new("list");
        std::fs::write(s.at("a"), b"").unwrap();
        std::fs::write(s.at("b"), b"").unwrap();
        std::fs::create_dir(s.at("c")).unwrap();
        assert_eq!(probe(&["list", &s.text("")]), (0, "PROBE list ok 0 n=3\n".into()));
        assert_eq!(probe(&["list", &format!("{}\\", s.text(""))]), (0, "PROBE list ok 0 n=3\n".into()));
        assert_eq!(probe(&["list", &s.text("c")]), (0, "PROBE list ok 0 n=0\n".into()));
        assert_eq!(probe(&["list", &s.text("none")]).0, 4);
    }

    #[test]
    fn write_makes_reads_back_and_deletes_its_file() {
        let s = Scratch::new("write");
        assert_eq!(probe(&["write", &s.text("")]), (0, "PROBE write ok 0\n".into()));
        assert_eq!(std::fs::read_dir(&s.0).unwrap().count(), 0);
        assert_eq!(probe(&["write", &s.text("none")]), (4, "PROBE write error 3\n".into()));
    }

    /// Whether `line` is a marker of a program that ran outside a container.
    fn marks_an_ordinary_program(line: &str) -> bool {
        line.starts_with("MARK appcontainer=0 integrity=")
            && matches!(field(line, "integrity"), Some("low" | "medium" | "high" | "system"))
            && matches!(field(line, "job"), Some("0" | "1"))
            && line.ends_with('\n')
            && line.lines().count() == 1
    }

    #[test]
    fn mark_writes_what_it_is_and_replaces_an_older_file() {
        let s = Scratch::new("mark");
        std::fs::write(s.at("m"), "an older and much longer text ".repeat(20)).unwrap();
        for name in ["m", "new"] {
            assert_eq!(probe(&["mark", &s.text(name)]), (0, "PROBE mark ok 0\n".into()));
            let line = std::fs::read_to_string(s.at(name)).unwrap();
            assert!(marks_an_ordinary_program(&line), "{line:?}");
        }
        assert_eq!(probe(&["mark", &s.text(r"none\m")]), (4, "PROBE mark error 3 q=create\n".into()));
    }

    #[test]
    fn shellexec_starts_both_programs_and_finds_their_traces() {
        // A path with spaces, so that each trace's name must stay one argument; older files are there, which say
        // something neither program says, and must be gone.
        let s = Scratch::new("shell exec");
        std::fs::write(s.at("a b.mark"), "MARK appcontainer=1 integrity=low job=1\n").unwrap();
        std::fs::write(s.at("a b.mark.cmd"), "an older text\n").unwrap();
        let (rc, line) = probe(&["shellexec", &s.text("a b.mark")]);
        assert_eq!(rc, 0, "{line}");
        assert!(line.starts_with("PROBE shellexec ok 0 n=0 mark=1 m_appcontainer=0 m_integrity="), "{line}");
        assert!(line.contains(" cmd=ok cmd_handle=1 cmd_mark=1 "), "{line}");
        assert!(line.ends_with('\n') && line.lines().count() == 1, "{line}");
        let order = [
            " n=", " mark=", " m_appcontainer=", " m_integrity=", " m_job=", " inst=", " cmd=", " cmd_handle=",
            " cmd_mark=", " ghost=", " init=",
        ];
        let at: Vec<usize> = order.iter().map(|k| line.find(k).unwrap_or_else(|| panic!("{line}"))).collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{line}");
        assert!(field(&line, "inst").is_some_and(|v| v.parse::<u64>().is_ok()), "{line}");
        // the program that does not exist is refused by its code, never answered yes
        assert!(field(&line, "ghost").is_some_and(|v| v.parse::<u32>().is_ok()), "{line}");
        let marker = std::fs::read_to_string(s.at("a b.mark")).unwrap();
        assert!(marks_an_ordinary_program(&marker), "{marker:?}");
        assert_eq!(std::fs::read_to_string(s.at("a b.mark.cmd")).unwrap(), "MARK cmd\r\n");
    }

    #[test]
    fn shellexec_calls_no_shell_when_what_is_at_either_path_cannot_be_deleted() {
        for (name, other) in [("m", "m.cmd"), ("m.cmd", "m")] {
            let s = Scratch::new("shellexec-stale");
            std::fs::create_dir(s.at(name)).unwrap();
            let (rc, line) = probe(&["shellexec", &s.text("m")]);
            assert_eq!(rc, 4, "{line}");
            let want = "PROBE shellexec error 5 q=stale mark=- inst=- cmd=- cmd_handle=- cmd_mark=- ghost=- init=";
            assert!(line.starts_with(want), "{line}");
            assert!(s.at(name).is_dir() && !s.at(other).exists());
        }
    }

    #[test]
    fn wdac_makes_its_file_and_may_change_its_access_list() {
        let s = Scratch::new("wdac");
        assert_eq!(probe(&["wdac", &s.text("own.txt")]), (0, "PROBE wdac ok 0\n".into()));
        assert!(s.at("own.txt").is_file());
        // The file must be new: one that is there is the making's own error, never a refusal.
        assert_eq!(probe(&["wdac", &s.text("own.txt")]), (4, "PROBE wdac error 80\n".into()));
    }

    #[test]
    fn open_opens_an_ordinary_file_for_reading() {
        let s = Scratch::new("open");
        std::fs::write(s.at("a.txt"), b"x").unwrap();
        assert_eq!(probe(&["open", &s.text("a.txt")]), (0, "PROBE open ok 0\n".into()));
        assert_eq!(probe(&["open", &s.text("none.txt")]), (4, "PROBE open error 2\n".into()));
    }

    #[test]
    fn fill_writes_its_mebibytes_and_holds_when_asked() {
        let s = Scratch::new("fill");
        assert_eq!(probe(&["fill", &s.text("f.bin"), "2"]), (0, "PROBE fill ok 0 n=2\n".into()));
        assert_eq!(std::fs::metadata(s.at("f.bin")).unwrap().len(), 2 * 1024 * 1024);
        let started = Instant::now();
        assert_eq!(probe(&["fill", &s.text("g.bin"), "1", "hold", "1"]), (0, "PROBE fill ok 0 n=1\n".into()));
        assert!(started.elapsed().as_millis() >= 1000);
        assert_eq!(probe(&["fill", &s.text("none\\f.bin"), "1"]), (4, "PROBE fill error 3\n".into()));
    }

    #[test]
    fn hardlink_makes_its_source_and_a_second_name() {
        let s = Scratch::new("hardlink");
        assert_eq!(probe(&["hardlink", &s.text("f1"), &s.text("f2")]), (0, "PROBE hardlink ok 0\n".into()));
        assert_eq!(std::fs::read(s.at("f1")).unwrap(), b"made-up\n");
        assert_eq!(std::fs::read(s.at("f2")).unwrap(), b"made-up\n");
        // The source exists now: it is used as it is, and the second name being taken is the link's own error.
        assert_eq!(probe(&["hardlink", &s.text("f1"), &s.text("f2")]), (4, "PROBE hardlink error 183\n".into()));
        // A source that cannot be made is an error, never a refusal.
        assert_eq!(probe(&["hardlink", &s.text("none\\f"), &s.text("f3")]), (4, "PROBE hardlink error 3\n".into()));
    }

    #[test]
    fn mkdeep_nests_its_folders_and_counts_them() {
        let s = Scratch::new("mkdeep");
        assert_eq!(probe(&["mkdeep", &s.text("t"), "5"]), (0, "PROBE mkdeep ok 0 n=5\n".into()));
        assert!(s.at(r"t\d\d\d\d").is_dir());
        assert!(!s.at(r"t\d\d\d\d\d").exists());
        assert_eq!(probe(&["mkdeep", &s.text("t"), "6"]), (0, "PROBE mkdeep ok 0 n=6\n".into()));
        assert_eq!(probe(&["mkdeep", &s.text(r"none\t"), "3"]), (4, "PROBE mkdeep error 3 n=0\n".into()));
    }

    #[test]
    fn make_gives_its_files_a_list_the_user_can_read_under() {
        let s = Scratch::new("make");
        for kind in ["packages", "object", "nolist"] {
            assert_eq!(probe(&["make", &s.text(kind), kind]), (0, "PROBE make ok 0\n".into()), "{kind}");
            assert_eq!(std::fs::read(s.at(kind)).unwrap(), b"made-up\n", "{kind}");
            // The file must be new: one that is there is the making's own error, never a refusal.
            assert_eq!(probe(&["make", &s.text(kind), kind]), (4, "PROBE make error 80 q=make\n".into()), "{kind}");
        }
        assert_eq!(probe(&["make", &s.text(r"none\d"), "deny"]), (4, "PROBE make error 3 q=make\n".into()));
    }

    #[test]
    fn ownimage_copies_an_image_and_loads_it() {
        let s = Scratch::new("ownimage");
        assert_eq!(probe(&["ownimage", PROBE, &s.text("own.dll")]), (0, "PROBE ownimage ok 0\n".into()));
        assert_eq!(std::fs::read(s.at("own.dll")).unwrap(), std::fs::read(PROBE).unwrap());
        let again = probe(&["ownimage", PROBE, &s.text("own.dll")]);
        assert_eq!(again, (4, "PROBE ownimage error 80 q=make\n".into()));
        let none = probe(&["ownimage", &s.text("none"), &s.text("x.dll")]);
        assert_eq!(none, (4, "PROBE ownimage error 2 q=read\n".into()));
        assert!(!s.at("x.dll").exists());
    }

    #[test]
    fn clear_removes_an_ordinary_folder_and_says_what_it_did_with_a_made_one() {
        let s = Scratch::new("clear");
        std::fs::create_dir(s.at("own")).unwrap();
        std::fs::write(s.at(r"own\f.txt"), b"x").unwrap();
        let clear = |name: &str| probe_in(Some(&s.0), &["clear", &s.text(name)]);
        assert_eq!(clear("own"), (0, "PROBE clear ok 0 x=plain\n".into()));
        assert!(!s.at("own").exists());
        // Which way removes a folder with a list of its own is the table's to show (`own.*`): here the answer only has
        // to be true. A folder may stay behind in the temporary folder if none does.
        for kind in ["deny", "ownerless"] {
            assert_eq!(probe(&["make", &s.text(kind), kind]), (0, "PROBE make ok 0\n".into()), "{kind}");
            let (rc, line) = clear(kind);
            assert!(line.starts_with("PROBE clear ") && line.lines().count() == 1, "{kind}: {line}");
            let way = matches!(field(&line, "x"), Some("plain" | "list" | "named" | "raised"));
            assert_eq!((rc == 0, way), (!s.at(kind).exists(), rc == 0), "{kind}: {line}");
        }
    }

    #[test]
    fn clear_touches_nothing_but_a_folder_of_its_own_below_the_working_folder() {
        let s = Scratch::new("clear-other");
        for dir in ["work", r"work\full", r"work\target", "beside"] {
            std::fs::create_dir(s.at(dir)).unwrap();
        }
        let files =
            [r"work\full\f.txt", r"work\full\more.txt", r"work\target\f.txt", r"beside\f.txt", r"work\file"];
        for file in files {
            std::fs::write(s.at(file), b"x").unwrap();
        }
        let link = Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J", "link", "target"])
            .current_dir(s.at("work"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(link.status.success(), "the test's junction could not be made");
        std::fs::create_dir(s.at(r"work\target\in")).unwrap();
        let work = s.at("work");
        let clear = |path: &str| probe_in(Some(&work), &["clear", path]);
        let error = |rest: &str| (4, format!("PROBE clear error {rest}\n"));
        // beside the working folder, the folder itself, a path that climbs out, and one that is not spelled whole
        let climbs = s.text(r"work\..\beside");
        for path in [s.text("beside"), s.text("work"), climbs, "full".into(), s.text(r"work\full\")] {
            assert_eq!(clear(&path), error("161 q=outside"), "{path}");
        }
        assert_eq!(clear(&s.text(r"work\link")), error("161 q=link"));
        assert_eq!(clear(&s.text(r"work\link\in")), error("161 q=link"));
        assert_eq!(clear(&s.text(r"work\file")), error("267 q=folder"));
        assert_eq!(clear(&s.text(r"work\full")), error("145 q=other"));
        // nothing there: every way says so, the last one only in a raised run
        let none = clear(&s.text(r"work\none"));
        let ways = "2 plain=2 list=2 named=2";
        assert!(none == error(ways) || none == error(&format!("{ways} raised=2")), "{none:?}");
        // everything is still there
        for file in files {
            assert!(s.at(file).is_file(), "{file}");
        }
        assert!(s.at(r"work\link").exists() && s.at(r"work\target\in").is_dir());
    }

    #[test]
    fn spin_waits_its_seconds() {
        assert_eq!(probe(&["spin", "0"]), (0, "PROBE spin ok 0\n".into()));
        let started = Instant::now();
        assert_eq!(probe(&["spin", "1"]), (0, "PROBE spin ok 0\n".into()));
        // The probe counts its second on GetTickCount64, which steps by up to 16 ms, so it may end that much early.
        let waited = started.elapsed().as_millis();
        assert!(waited >= 1000 - 16, "{waited} ms");
    }

    #[test]
    fn stdin_counts_what_arrives_to_its_end() {
        assert_eq!(probe(&["stdin"]), (0, "PROBE stdin ok 0 n=0\n".into()));
        let mut child = Command::new(PROBE)
            .arg("stdin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        {
            use std::io::Write;
            let mut input = child.stdin.take().unwrap();
            input.write_all(&vec![b'x'; 100_000]).unwrap();
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.stderr.is_empty());
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(String::from_utf8(out.stdout).unwrap(), "PROBE stdin ok 0 n=100000\n");
    }

    #[test]
    fn env_gives_a_length_and_whether_the_value_is_inside_the_working_folder() {
        let s = Scratch::new("env");
        let inside = s.text("sub");
        let line = |name: &str, value: &str| {
            let out = Command::new(PROBE)
                .args(["env", name])
                .env(name, value)
                .current_dir(&s.0)
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(out.stderr.is_empty());
            (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
        };
        let n = inside.encode_utf16().count();
        let want_in = format!("PROBE env ok 0 n={n} inside=1\n");
        assert_eq!(line("LAZYMKV_PROBE_TEST", &inside), (0, want_in.clone()));
        assert_eq!(line("LAZYMKV_PROBE_TEST", &inside.to_uppercase()), (0, want_in));
        let folder = s.text("");
        let want_same = format!("PROBE env ok 0 n={} inside=1\n", folder.encode_utf16().count());
        assert_eq!(line("LAZYMKV_PROBE_TEST", &folder), (0, want_same));
        let beside = format!("{folder}x");
        let want_beside = format!("PROBE env ok 0 n={} inside=0\n", beside.encode_utf16().count());
        assert_eq!(line("LAZYMKV_PROBE_TEST", &beside), (0, want_beside));
        let parent = s.0.parent().unwrap().to_str().unwrap().to_string();
        let want_parent = format!("PROBE env ok 0 n={} inside=0\n", parent.encode_utf16().count());
        assert_eq!(line("LAZYMKV_PROBE_TEST", &parent), (0, want_parent));
        let missing = probe_in(Some(&s.0), &["env", "LAZYMKV_PROBE_TEST_NEVER_SET"]);
        assert_eq!(missing, (4, "PROBE env error 203\n".into()));
    }

    #[test]
    fn handles_counts_by_kind_and_sums_them() {
        // The standard library starts a child with inheritance on, so every inheritable handle of this test program
        // (such as the standard handles it was itself given) reaches the probe besides its three: n=0 cannot be
        // promised here. The line's form and its sum are.
        let s = Scratch::new("handles");
        let (rc, line) = probe_in(Some(&s.0), &["handles"]);
        assert_eq!(rc, 0, "{line}");
        assert!(line.starts_with("PROBE handles ok 0 n="), "{line}");
        let num = |k: &str| field(&line, k).and_then(|v| v.parse::<i64>().ok()).unwrap_or_else(|| panic!("{line}"));
        assert_eq!(num("n"), num("disk") + num("char") + num("pipe"), "{line}");
        assert!(matches!(field(&line, "cwd"), Some("0" | "1")), "{line}");
        // An ordinary process may list its own handles, so the walk is never taken here.
        assert_eq!(field(&line, "via"), Some("list"), "{line}");
        let strict = field(&line, "strict").unwrap_or_else(|| panic!("{line}"));
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        assert!(!strict.is_empty() && strict.bytes().all(hex), "{line}");
        let order = ["disk=", " char=", " pipe=", " cwd=", " via=", " strict=", " cwdvia=", " dot=", " id=", " path="];
        let at: Vec<usize> = order.iter().map(|k| line.find(k).unwrap_or_else(|| panic!("{line}"))).collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{line}");
        assert!(line.ends_with('\n') && line.lines().count() == 1);
    }

    #[test]
    fn handles_takes_the_working_folder_from_the_process_parameters() {
        // The working folder the test chose is the process's own: its handle is named by the parameters, recognised
        // as such, and not counted (`n` is not pinned: this program's inheritable handles may reach the probe).
        let s = Scratch::new("handles-cwd");
        let (rc, line) = probe_in(Some(&s.0), &["handles"]);
        assert_eq!(rc, 0, "{line}");
        assert_eq!(field(&line, "cwd"), Some("1"), "{line}");
        assert_eq!(field(&line, "cwdvia"), Some("params"), "{line}");
        assert_eq!(field(&line, "dot"), Some("1"), "{line}");
    }

    #[test]
    fn spawn_of_the_probe_itself_prints_only_its_own_line() {
        // The table's control of `spawn.self`: the probe, uncontained, starts itself (`spin 0`). The child must not
        // reach this probe's standard output or standard error, so the answer is exactly one line.
        let out = run_in(None, &["spawn", PROBE]);
        assert!(out.stderr.is_empty(), "{:?}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8(out.stdout).unwrap(), "PROBE spawn ok 0\n");
        assert_eq!(out.status.code(), Some(0));
    }

    #[test]
    fn token_tells_an_ordinary_token() {
        let (rc, line) = probe(&["token"]);
        assert_eq!(rc, 0, "{line}");
        assert!(line.starts_with("PROBE token ok 0 appcontainer=0 lpac=0 integrity="), "{line}");
        assert!(matches!(field(&line, "integrity"), Some("low" | "medium" | "high" | "system")), "{line}");
        assert!(field(&line, "capabilities").is_some_and(|v| v.parse::<u32>().is_ok()), "{line}");
        assert!(field(&line, "privileges").is_some_and(|v| v.parse::<u32>().is_ok()), "{line}");
        assert!(matches!(field(&line, "admin"), Some("0" | "1")), "{line}");
    }

    #[test]
    fn ownsta_tells_the_rights_on_the_station_it_is_on() {
        // Whichever station the tests run on, its own user may read its attributes, and no try fails in another way.
        let (rc, line) = probe(&["ownsta"]);
        assert_eq!(rc, 0, "{line}");
        assert!(line.starts_with("PROBE ownsta ok 0 granted=0x"), "{line}");
        assert!(line.ends_with(" other=0\n") && line.lines().count() == 1, "{line}");
        let digits = field(&line, "granted").and_then(|v| v.strip_prefix("0x")).unwrap_or_else(|| panic!("{line}"));
        assert_eq!(digits.len(), 8, "{line}");
        assert_ne!(u32::from_str_radix(digits, 16).unwrap() & 0x0002, 0, "{line}");
    }

    #[test]
    fn policies_are_all_off_for_an_ordinary_process() {
        assert_eq!(probe(&["policies"]), (0, "PROBE policies ok 0 child=0 extension=0 remote=0 lowlabel=0\n".into()));
    }
}
