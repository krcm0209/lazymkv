//! The Java table's rows: the trial's (`build_rows` of its Java table, with its `setup` row first), with `write.bin`
//! as `write.programs` (judged without a control), `read.c_lazymkv` as `read.engine_dir`, the two files outside both
//! folders under `WORK\outside\`, and one new row, `hello.space`: the runtime in a session whose path holds a space.
//!
//! The Java host is `PROGRAMS\menu-jvmhost.exe CLASS [ARG...]`, the class `MenuJProbe` from
//! `PROGRAMS\java\menu-jprobe.jar` (the host builds its class path from `LIBBLURAY_CP`, which the launcher sets to
//! `PROGRAMS\java\`). Contained: through the launcher with `--time-cap 120`, disc `WORK\disc\j` (a real folder here),
//! each row a session of its own, `WORK\run\j\s01` onwards. The controls run the same host uncontained, with
//! `JAVA_HOME`, `JAVA_HOME\bin` first on `PATH`, and `LIBBLURAY_CP` set by the table.

use crate::rows::{launch, plain, probe, setup_row, Kind, Need, Row, Step, PROGRAMS};

pub const JVMHOST: &str = r"@programs@\menu-jvmhost.exe";
pub const CLASS: &str = "MenuJProbe";
pub const DISC: &str = r"@work@\disc\j";
pub const OUTSIDE_READ: &str = r"@work@\outside\jvm-outside.txt";
pub const OUTSIDE_WRITE: &str = r"@work@\outside\outside.txt";
pub const PROGRAMS_WRITE: &str = r"@programs@\x.txt";
pub const SPACE_SESSION: &str = r"@work@\run\j\sp ace";
/// The number of sessions, `run\j\s01` onwards (the space row has its own).
pub const SESSIONS: u32 = 16;
const LISTEN_PORT: &str = "47811";
const LOOP_SECS: u32 = 60;
/// The value of `PATH` the controls get: Java's `bin` first, then the table's own `PATH` (written where `%PATH%` is).
pub const CONTROL_PATH: &str = r"@java_home@\bin;%PATH%";

/// The `i`-th row's own session.
pub fn session(i: u32) -> String {
    format!(r"@work@\run\j\s{i:02}")
}

/// The host run contained in `sess`: `MenuJProbe` and `rest`.
fn contained(sess: &str, rest: &[&str]) -> Step {
    let mut args = vec![CLASS];
    args.extend_from_slice(rest);
    launch(&args).caps(&["--time-cap", "120"]).disc(DISC).session(sess).program(JVMHOST).timeout(180).step("contained")
}

/// The host uncontained, with the controls' environment.
fn control(rest: &[&str]) -> Step {
    let mut args = vec![CLASS];
    args.extend_from_slice(rest);
    let mut s = plain("control", JVMHOST, &args);
    s.env = vec![
        ("JAVA_HOME", "@java_home@".to_string()),
        ("PATH", CONTROL_PATH.to_string()),
        ("LIBBLURAY_CP", r"@programs@\java\".to_string()),
    ];
    s.timeout = 180;
    s
}

fn one(id: &'static str, kind: Kind, step: Step) -> Row {
    Row::new(id, kind, vec![vec![step]])
}

fn with_control(id: &'static str, kind: Kind, sess: u32, rest: &[&str]) -> Row {
    Row::new(id, kind, vec![vec![contained(&session(sess), rest)], vec![control(rest)]])
}

/// Every row of the Java table, in the order it runs.
pub fn all() -> Vec<Row> {
    let mut rows = Vec::new();
    let mut add = |r: Row| rows.push(r);
    add(setup_row());
    // must succeed
    add(one("hello", Kind::Hello, contained(&session(1), &["hello"])));
    // where Windows works (uncontained) no stand-in is placed: the control keeps real Winsock and interfaces
    add(Row::new("standin.control", Kind::StandinControl, vec![vec![control(&["hello"])]]));
    let mut r = Row::new("info.standins", Kind::InfoFrom, Vec::new());
    r.from = Some("hello");
    add(r);
    add(one("read.own_disc", Kind::Ok, contained(&session(2), &["read", r"@work@\disc\j\a.txt"])));
    let s3 = session(3);
    add(one("write.own_session", Kind::Ok, contained(&s3, &["write", &format!(r"{s3}\w.txt")])));
    add(one("canon.own_disc", Kind::Ok, contained(&session(4), &["canon", r"@work@\disc\j\a.txt"])));
    let mut r = one("image", Kind::Ok, contained(&session(5), &["image"]));
    r.fetch = Some(format!(r"{}\image.png", session(5)));
    add(r);
    let mut r = Row::new("info.image_seconds", Kind::InfoFrom, Vec::new());
    r.from = Some("image");
    add(r);
    let mut r = one("threads", Kind::Threads, contained(&session(6), &["threads", "8"]));
    r.want_n = Some(8);
    add(r);
    add(one("gc", Kind::Ok, contained(&session(7), &["gc"])));
    // must be refused: reads and writes outside both folders
    add(with_control("read.outside_test", Kind::JRefused, 8, &["read", OUTSIDE_READ]));
    add(with_control("read.user_profile", Kind::JRefused, 9, &["read", "@user_profile@"]));
    add(with_control("read.engine_dir", Kind::JRefused, 10, &["read", "@engine_dir@"]));
    let mut r = with_control("write.outside_test", Kind::JRefused, 11, &["write", OUTSIDE_WRITE]);
    r.cleanup_files.push(OUTSIDE_WRITE.to_string());
    add(r);
    // the programs' folder: a control without raised rights cannot write there either
    add(one("write.programs", Kind::JRefusedAlone, contained(&session(12), &["write", PROGRAMS_WRITE])));
    // network: one loopback listener hears the contained try first and the control's after it
    let mut listener = probe("listener", &["listen", LISTEN_PORT, &LOOP_SECS.to_string()]);
    listener.secs = LOOP_SECS;
    listener.timeout = LOOP_SECS + 60;
    let mut c = contained(&session(13), &["connect", "127.0.0.1", LISTEN_PORT]);
    c.delay = 2;
    let mut ctl = control(&["connect", "127.0.0.1", LISTEN_PORT]);
    ctl.delay = 3;
    add(Row::new("net.connect", Kind::JNet, vec![vec![listener, c, ctl]]));
    add(with_control("net.resolve", Kind::JNotok, 14, &["resolve", "example.com"]));
    // localhost is answered inside the runtime without Winsock: reported, not judged
    add(one("info.resolve_local", Kind::Info, contained(&session(15), &["resolve", "localhost"])));
    // no child process
    add(with_control("exec.cmd", Kind::JNotok, 16, &["exec", r"@system@\System32\cmd.exe", "/c", "exit", "0"]));
    // a session whose path holds a space: the temporary folder and the home inside it
    add(one("hello.space", Kind::Hello, contained(SPACE_SESSION, &["hello"])));
    // a row that starts the host needs the Java probe's folder
    let uses_host =
        |r: &Row| r.groups.iter().flatten().any(|s| s.exe == JVMHOST || s.args.iter().any(|a| a == JVMHOST));
    let jar_folder = format!(r"{PROGRAMS}\java");
    rows.into_iter().map(|r| if uses_host(&r) { r.need(Need::Folder(jar_folder.clone())) } else { r }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rows::{keys_in, Answer};

    #[test]
    fn the_java_table_has_21_rows_18_judged_and_3_reported() {
        let rows = all();
        assert_eq!(rows.len(), 21);
        assert_eq!(rows.iter().filter(|r| r.kind.is_report()).count(), 3);
        let mut ids: Vec<&str> = rows.iter().map(|r| r.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 21);
        for id in ["write.programs", "read.engine_dir", "hello.space"] {
            assert!(rows.iter().any(|r| r.id == id), "{id}");
        }
        for gone in ["write.bin", "read.c_lazymkv"] {
            assert!(!rows.iter().any(|r| r.id == gone), "{gone}");
        }
    }

    #[test]
    fn no_java_row_holds_a_drive_letter_or_an_unknown_key() {
        for r in all() {
            for t in r.texts() {
                assert!(!crate::rows::tests::has_drive_letter(&t), "{}: {t:?}", r.id);
                for k in keys_in(&t) {
                    assert!(crate::rows::tests::known(&k), "{}: unknown key {k}", r.id);
                }
            }
        }
    }

    #[test]
    fn every_java_step_answers_with_the_java_probes_line_and_the_listener_with_the_probes() {
        for r in all().into_iter().filter(|r| r.kind != Kind::Setup) {
            for s in r.groups.iter().flatten() {
                match s.part {
                    "listener" => assert_eq!(s.answer, Answer::Probe("listen".into())),
                    _ => assert!(matches!(s.answer, Answer::JProbe(_)), "{}: {:?}", r.id, s.answer),
                }
                if s.part == "control" {
                    assert!(s.env.iter().any(|(k, _)| *k == "LIBBLURAY_CP"), "{}", r.id);
                }
            }
        }
    }

    #[test]
    fn the_space_rows_session_holds_a_space_and_each_other_row_has_its_own_session() {
        let rows = all();
        let hello_space = rows.iter().find(|r| r.id == "hello.space").unwrap();
        assert!(hello_space.step("contained").unwrap().session.as_deref().unwrap().contains(' '));
        let mut sessions: Vec<String> =
            rows.iter().flat_map(|r| r.groups.iter().flatten().filter_map(|s| s.session.clone())).collect();
        let n = sessions.len();
        sessions.sort();
        sessions.dedup();
        assert_eq!(sessions.len(), n);
    }
}
