//! The built launcher, started as a program. Each test makes its own folders under the system's temporary folder and
//! removes them. Every assertion holds whether or not a contained program can start on the machine (a hosted runner
//! may refuse it), and none needs the container's profile.

#![cfg(windows)]

// In a test build the built program refuses to run under cargo's name (MR2-R12, MR2-E6), so only the one test below
// exists there and every other test only in the real build.

#[cfg(not(any(
    lazymkv_menu_launch_leaves_out = "container",
    lazymkv_menu_launch_leaves_out = "job",
    lazymkv_menu_launch_leaves_out = "handles",
    lazymkv_menu_launch_leaves_out = "lpac",
    lazymkv_menu_launch_leaves_out = "station",
    lazymkv_menu_launch_leaves_out = "mitigations",
)))]
mod real_build {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Mutex, MutexGuard};

    const LAUNCHER: &str = env!("CARGO_BIN_EXE_lazymkv-menu-launch");
    const REPARSE_POINT: u32 = 0x400;

    static NEXT: AtomicU32 = AtomicU32::new(0);

    /// The user's lock is one for every launch of this user, so two tests that launch at once could meet as `busy`: a
    /// test holds the turn from its first launch to its end, and `launch` asks for it. The lock's file stays after a
    /// launch; the turn's end removes it, so that no test meets another's.
    static TURN: Mutex<()> = Mutex::new(());

    struct Turn {
        _guard: MutexGuard<'static, ()>,
    }

    impl Drop for Turn {
        fn drop(&mut self) {
            // The turn is given on only after this: its guard is dropped last.
            let _ = std::fs::remove_file(AtUserLock::path());
        }
    }

    fn turn() -> Turn {
        Turn { _guard: TURN.lock().unwrap_or_else(|e| e.into_inner()) }
    }

    /// A folder of one test's own, spelled as Windows names it (the temporary folder's own spelling may hold a short
    /// name), removed with everything in it when dropped.
    struct Tree {
        root: PathBuf,
    }

    impl Tree {
        fn new(test: &str) -> Tree {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("lazymkv-menu-launch-program-{}-{n}-{test}", std::process::id());
            let base = std::env::temp_dir().join(name);
            std::fs::create_dir(&base).expect("the test's folder could not be made");
            let real = std::fs::canonicalize(&base).expect("the test's folder could not be read back");
            let text = real.to_str().expect("the temporary folder is not Unicode").to_string();
            let text = text.strip_prefix(r"\\?\").unwrap_or(&text).to_string();
            Tree { root: PathBuf::from(text) }
        }

        fn at(&self, rel: &str) -> PathBuf {
            self.root.join(rel)
        }

        fn text(&self, rel: &str) -> String {
            self.at(rel).to_str().unwrap().to_string()
        }

        fn dir(&self, rel: &str) -> PathBuf {
            let p = self.at(rel);
            std::fs::create_dir_all(&p).unwrap();
            p
        }

        /// A stand-in program in the folder `rel`: a copy of the launcher, named `drv.exe`.
        fn program(&self, rel: &str) -> String {
            let p = self.dir(rel).join("drv.exe");
            std::fs::copy(LAUNCHER, &p).unwrap();
            p.to_str().unwrap().to_string()
        }

        /// A junction at `link` to the folder `target`; None when Windows made none (the caller says why it skips).
        fn junction(&self, link: &str, target: &str) -> Option<PathBuf> {
            let at = self.at(link);
            let target = self.at(target);
            let made = Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&at).arg(target).output().ok()?;
            if made.status.success() && at.symlink_metadata().is_ok() {
                Some(at)
            } else {
                None
            }
        }

        /// Every name under the folder, as `kind path size`, sorted; links are listed, never entered.
        fn listing(&self) -> Vec<String> {
            fn walk(base: &Path, p: &Path, out: &mut Vec<String>) {
                for e in std::fs::read_dir(p).unwrap() {
                    let path = e.unwrap().path();
                    let meta = path.symlink_metadata().unwrap();
                    let rel = path.strip_prefix(base).unwrap().to_str().unwrap().to_string();
                    let link = meta.file_attributes() & REPARSE_POINT != 0;
                    let kind = if link { "link" } else if meta.is_dir() { "dir" } else { "file" };
                    out.push(format!("{kind} {rel} {}", if meta.is_dir() { 0 } else { meta.len() }));
                    if meta.is_dir() && !link {
                        walk(base, &path, out);
                    }
                }
            }
            let mut out = Vec::new();
            walk(&self.root, &self.root, &mut out);
            out.sort();
            out
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            // A junction is removed as a link: std does not follow it.
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// The usual layout: the programs' folder `p` holding `drv.exe`, Java's home `j`, and the work folder `w` with the
    /// disc tree `disc\d` and the folder `run`.
    fn layout(test: &str) -> Tree {
        let t = Tree::new(test);
        t.program("p");
        t.dir("j");
        t.dir(r"w\disc\d");
        std::fs::write(t.at(r"w\disc\d\clip.bin"), b"abc").unwrap();
        t.dir("w\\run");
        t
    }

    /// A launch's arguments: the three folders, then the disc tree, the session and the program.
    fn launch_args(folders: [&str; 3], disc: &str, session: &str, program: &str) -> Vec<String> {
        let [programs, work, java] = folders;
        ["--programs", programs, "--work", work, "--java-home", java, disc, session, program]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    /// What the launcher said: its exit code and its one line.
    struct Said {
        code: i32,
        line: String,
    }

    /// Starts the launcher with `args`; it must write exactly one line to standard output, nothing to standard error,
    /// and never `left_out=` (the real build).
    fn launch(_turn: &Turn, args: &[String]) -> Said {
        let out = Command::new(LAUNCHER).args(args).output().expect("the launcher did not start");
        let text = String::from_utf8(out.stdout).expect("the line is not UTF-8");
        assert!(out.stderr.is_empty(), "standard error was written: {:?}", String::from_utf8_lossy(&out.stderr));
        assert!(text.ends_with('\n') && text.lines().count() == 1, "not one line: {text:?}");
        assert!(!text.contains("left_out="), "the real build printed left_out=: {text:?}");
        Said { code: out.status.code().expect("no exit code"), line: text.trim_end().to_string() }
    }

    #[test]
    fn every_refusal_makes_nothing() {
        let turn = turn();
        let t = layout("refusals");
        let (p, w, j) = (t.text("p"), t.text("w"), t.text("j"));
        let (disc, session, program) = (t.text(r"w\disc\d"), t.text(r"w\run\s"), t.text(r"p\drv.exe"));
        t.dir("elsewhere");
        t.dir(r"p\w2\disc\d");
        t.dir(r"p\w2\run");
        let in_run = t.program(r"w\run\p");
        t.dir(r"w\disc\jh");
        t.dir(r"w\run\jh");
        let mut cases: Vec<(&str, Vec<String>, &str)> = vec![
            ("a relative disc", launch_args([&p, &w, &j], r"w\disc\d", &session, &program), "absolute"),
            ("a disc outside disc", launch_args([&p, &w, &j], &t.text("elsewhere"), &session, &program), "outside"),
            (
                "a session five parts deep",
                launch_args([&p, &w, &j], &disc, &t.text(r"w\run\a\b\c\d"), &program),
                "deep",
            ),
            ("a program outside", launch_args([&p, &w, &j], &disc, &session, &t.text(r"j\drv.exe")), "program"),
            (
                "the work folder inside the programs' folder",
                launch_args([&p, &t.text(r"p\w2"), &j], &t.text(r"p\w2\disc\d"), &t.text(r"p\w2\run\s"), &program),
                "overlap",
            ),
            (
                "the programs' folder inside run",
                launch_args([&t.text(r"w\run\p"), &w, &j], &disc, &session, &in_run),
                "overlap",
            ),
            (
                "Java's home inside disc",
                launch_args([&p, &w, &t.text(r"w\disc\jh")], &disc, &session, &program),
                "reserved",
            ),
            (
                "Java's home inside run",
                launch_args([&p, &w, &t.text(r"w\run\jh")], &disc, &session, &program),
                "reserved",
            ),
            ("a missing Java home", launch_args([&p, &w, &t.text("none")], &disc, &session, &program), "missing"),
            ("a non-ASCII session", launch_args([&p, &w, &j], &disc, &t.text("w\\run\\s\u{e9}"), &program), "ascii"),
        ];
        match t.junction(r"w\disc\j", r"w\disc\d") {
            Some(link) => {
                let link = link.to_str().unwrap().to_string();
                cases.push(("a junction as the disc", launch_args([&p, &w, &j], &link, &session, &program), "link"));
            }
            None => println!("skipped: a junction as the disc: mklink /J made no junction on this machine"),
        }
        for (what, args, reason) in cases {
            let before = t.listing();
            let said = launch(&turn, &args);
            assert_eq!(said.code, 64, "{what}: {}", said.line);
            let want = format!("SBRUN rc=64 cause=refused reason={reason} seconds=0.0 peak_mb=0 left=0");
            assert_eq!(said.line, want, "{what}");
            assert_eq!(t.listing(), before, "{what}: the launcher made or changed something");
        }
    }

    /// `layout`'s launch into the session `w\run\s`, with the floors given (in MiB) before the folders.
    fn with_floors(t: &Tree, free: &str, commit: &str) -> Vec<String> {
        let mut args: Vec<String> =
            ["--free-floor-mb", free, "--commit-floor-mb", commit].iter().map(|s| s.to_string()).collect();
        args.extend(launch_args(
            [&t.text("p"), &t.text("w"), &t.text("j")],
            &t.text(r"w\disc\d"),
            &t.text(r"w\run\s"),
            &t.text(r"p\drv.exe"),
        ));
        args
    }

    #[test]
    fn a_commit_floor_no_machine_has_ends_with_65_and_leaves_only_the_lock() {
        let turn = turn();
        let t = layout("commit-floor");
        let mut want = t.listing();
        // 1 TiB, the largest the option takes; the space floor is looked at first, so it is set low
        let said = launch(&turn, &with_floors(&t, "1", "1048576"));
        assert_eq!(said.code, 65, "{}", said.line);
        assert_eq!(said.line, "SBRUN rc=65 cause=folders reason=memory seconds=0.0 peak_mb=0 left=0");
        want.push(r"file w\launch.lock 0".to_string());
        want.sort();
        assert_eq!(t.listing(), want, "more than the lock was made");
    }

    #[test]
    fn a_file_where_the_sessions_home_should_be_ends_with_65() {
        let turn = turn();
        let t = layout("home-file");
        t.dir(r"w\run\s");
        std::fs::write(t.at(r"w\run\s\home"), b"mine").unwrap();
        let said = launch(&turn, &with_floors(&t, "1", "1"));
        assert_eq!(said.code, 65, "{}", said.line);
        let want = "SBRUN rc=65 cause=folders call=session_entry_not_a_folder error=183 seconds=0.0 peak_mb=0 left=0";
        assert_eq!(said.line, want);
        assert_eq!(std::fs::read(t.at(r"w\run\s\home")).unwrap(), b"mine");
        assert!(!t.at(r"w\run\s\tmp").exists(), "the session's folders were made past the file");
    }

    #[test]
    fn an_output_file_with_a_second_name_ends_with_65_and_is_left_alone() {
        let turn = turn();
        let t = layout("output-link");
        t.dir(r"w\run\s");
        std::fs::write(t.at("other.txt"), b"mine").unwrap();
        std::fs::hard_link(t.at("other.txt"), t.at(r"w\run\s\stdout.txt")).unwrap();
        let said = launch(&turn, &with_floors(&t, "1", "1"));
        assert_eq!(said.code, 65, "{}", said.line);
        let want = "SBRUN rc=65 cause=folders call=stdout_txt_not_plain error=183 seconds=0.0 peak_mb=0 left=0";
        assert_eq!(said.line, want);
        assert_eq!(std::fs::read(t.at("other.txt")).unwrap(), b"mine");
        assert!(t.at(r"w\run\s\stdout.txt").exists());
    }

    /// The container's profile folder, looked up by its name under the user's local application data.
    fn profile_folder() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Packages").join("lazymkv.menu"))
    }

    #[test]
    fn the_set_up_refuses() {
        let turn = turn();
        let t = Tree::new("setup");
        let w = t.dir("w");
        let w = w.to_str().unwrap();
        t.dir("target");
        let profile_before = profile_folder().map(|p| p.exists());
        let mut cases: Vec<(Vec<String>, &str)> = vec![
            (vec!["--setup".into()], "usage"),
            (vec!["--setup".into(), "--work".into(), r"w\x".into()], "absolute"),
            (vec!["--setup".into(), "--work".into(), w.into(), "--fourth".into()], "usage"),
        ];
        match t.junction("link", "target") {
            Some(link) => cases.push((vec!["--setup".into(), "--work".into(), link.to_str().unwrap().into()], "link")),
            None => println!("skipped: a junction as the work folder: mklink /J made no junction on this machine"),
        }
        for (args, call) in cases {
            let before = t.listing();
            let said = launch(&turn, &args);
            assert_eq!(said.code, 64, "{args:?}: {}", said.line);
            assert_eq!(said.line, format!("SBRUN setup failed call={call} error=0"), "{args:?}");
            assert_eq!(t.listing(), before, "{args:?}: the set-up made or changed something");
        }
        assert_eq!(profile_folder().map(|p| p.exists()), profile_before, "a refused set-up made the profile");
    }

    #[test]
    fn a_busy_lock_is_said_and_changes_nothing() {
        let turn = turn();
        let t = layout("busy");
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(t.at(r"w\launch.lock"))
            .unwrap();
        let before = t.listing();
        let args = launch_args(
            [&t.text("p"), &t.text("w"), &t.text("j")],
            &t.text(r"w\disc\d"),
            &t.text(r"w\run\s"),
            &t.text(r"p\drv.exe"),
        );
        let said = launch(&turn, &args);
        assert_eq!(said.code, 70, "{}", said.line);
        assert_eq!(said.line, "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0");
        assert_eq!(t.listing(), before);
        drop(lock);
    }

    /// A thing a test puts at the user's lock's place, or the lock held there: taken away when dropped.
    struct AtUserLock {
        path: PathBuf,
        held: Option<std::fs::File>,
    }

    impl AtUserLock {
        fn path() -> PathBuf {
            let local = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA is not set");
            PathBuf::from(local).join("lazymkv-menu-launch.lock")
        }

        /// The user's lock, held as another launcher holds it.
        fn held(_turn: &Turn) -> AtUserLock {
            let path = AtUserLock::path();
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(&path)
                .expect("the test could not hold the user's lock");
            AtUserLock { path, held: Some(file) }
        }
    }

    impl Drop for AtUserLock {
        fn drop(&mut self) {
            drop(self.held.take());
            let _ = if self.path.is_dir() {
                std::fs::remove_dir_all(&self.path)
            } else {
                std::fs::remove_file(&self.path)
            };
        }
    }

    #[test]
    fn a_busy_users_lock_is_said_and_changes_nothing() {
        let turn = turn();
        let t = layout("busy-user");
        // The work folder's lock is taken first, and its file stays: it is there before, so nothing may change.
        std::fs::write(t.at(r"w\launch.lock"), b"").unwrap();
        let before = t.listing();
        let held = AtUserLock::held(&turn);
        let said = launch(&turn, &with_floors(&t, "1", "1"));
        assert_eq!(said.code, 70, "{}", said.line);
        assert_eq!(said.line, "SBRUN rc=70 cause=setup call=busy error=32 seconds=0.0 peak_mb=0 left=0");
        assert_eq!(t.listing(), before);
        assert!(AtUserLock::path().exists(), "the held lock's file was deleted");
        let work = std::fs::OpenOptions::new().read(true).share_mode(0).open(t.at(r"w\launch.lock"));
        assert!(work.is_ok(), "the work folder's lock is still held: {work:?}");
        drop(held);
    }

    /// The user's lock file stays after a launch, plain and empty, and the next launch takes the lock again at once:
    /// after one that ends at a floor (an early way out) and one that ends after its folders were tried (the release at
    /// the end).
    #[test]
    fn the_users_lock_file_stays_and_the_next_launch_takes_it() {
        let turn = turn();
        let path = AtUserLock::path();
        let t = layout("user-lock-stays");
        t.dir(r"w\run\s");
        std::fs::write(t.at(r"w\run\s\home"), b"mine").unwrap();
        for (what, commit, start) in [
            ("a floor", "1048576", "SBRUN rc=65 cause=folders reason=memory "),
            ("the folders", "1", "SBRUN rc=65 cause=folders call=session_entry_not_a_folder "),
        ] {
            let _ = std::fs::remove_file(&path);
            assert!(!path.exists(), "the lock file of an earlier launch could not be removed");
            for n in ["first", "second"] {
                let said = launch(&turn, &with_floors(&t, "1", commit));
                assert_eq!(said.code, 65, "{what}, {n}: {}", said.line);
                assert!(said.line.starts_with(start), "{what}, {n}: {}", said.line);
                let meta = path.symlink_metadata().expect("the user's lock file is not there after a launch");
                assert!(meta.is_file() && meta.len() == 0, "{what}, {n}: {meta:?}");
            }
        }
    }

    #[test]
    fn a_users_lock_that_is_not_a_plain_file_is_refused_and_left() {
        let turn = turn();
        let path = AtUserLock::path();
        let t = layout("user-lock-odd");
        let want = "SBRUN rc=70 cause=setup call=user_lock_not_plain error=183 seconds=0.0 peak_mb=0 left=0";
        // What an earlier launch may have left would be in the way.
        let _ = std::fs::remove_file(&path);
        std::fs::create_dir(&path).unwrap();
        let folder = AtUserLock { path: path.clone(), held: None };
        std::fs::write(path.join("mine.txt"), b"mine").unwrap();
        let said = launch(&turn, &with_floors(&t, "1", "1"));
        assert_eq!((said.code, said.line.as_str()), (70, want), "a folder");
        assert_eq!(std::fs::read(path.join("mine.txt")).unwrap(), b"mine");
        drop(folder);
        std::fs::write(t.at("other.txt"), b"mine").unwrap();
        if let Err(e) = std::fs::hard_link(t.at("other.txt"), &path) {
            println!("skipped: a file with two names: no hard link could be made here ({e})");
            return;
        }
        let _link = AtUserLock { path: path.clone(), held: None };
        let said = launch(&turn, &with_floors(&t, "1", "1"));
        assert_eq!((said.code, said.line.as_str()), (70, want), "a file with two names");
        assert_eq!(std::fs::read(&path).unwrap(), b"mine");
    }

    /// A work folder deeper than the removal's walk goes (36 levels). The removal deletes the profile only after that
    /// walk went well, so in this folder it fails before it and leaves the user's profile alone.
    fn deep_work(t: &Tree) -> PathBuf {
        let w = t.dir("w");
        t.dir(&format!("w{}", r"\d".repeat(40)));
        w
    }

    /// `form` (`setup` or `teardown`) with the user's lock held says `busy` and changes nothing. A removal that wrongly
    /// got past the lock would fail in the deep folder.
    fn busy_form(form: &str) {
        let turn = turn();
        let t = Tree::new(form);
        let w = deep_work(&t);
        std::fs::write(w.join("launch.lock"), b"").unwrap();
        let before = t.listing();
        let profile_before = profile_folder().map(|p| p.exists());
        let _held = AtUserLock::held(&turn);
        let said = launch(&turn, &[format!("--{form}"), "--work".into(), w.to_str().unwrap().into()]);
        assert_eq!(said.code, 70, "{}", said.line);
        assert_eq!(said.line, format!("SBRUN {form} failed call=busy error=32"));
        assert_eq!(t.listing(), before);
        assert_eq!(profile_folder().map(|p| p.exists()), profile_before, "the container's profile was made or deleted");
    }

    #[test]
    fn the_set_up_says_busy_while_the_users_lock_is_held() {
        busy_form("setup");
    }

    #[test]
    fn the_removal_says_busy_while_the_users_lock_is_held() {
        busy_form("teardown");
    }

    /// The removal takes the user's lock file away with it, also when the removal itself failed (here at its walk).
    #[test]
    fn the_users_lock_file_goes_with_the_removal() {
        let turn = turn();
        let path = AtUserLock::path();
        let t = Tree::new("removal-lock");
        let w = deep_work(&t);
        // As a launch leaves it.
        std::fs::write(&path, b"").unwrap();
        let profile_before = profile_folder().map(|p| p.exists());
        let said = launch(&turn, &["--teardown".into(), "--work".into(), w.to_str().unwrap().into()]);
        assert_eq!(said.code, 70, "{}", said.line);
        assert_eq!(said.line, "SBRUN teardown failed call=walk_depth error=111");
        assert!(!path.exists(), "the user's lock file was left by the removal");
        assert_eq!(profile_folder().map(|p| p.exists()), profile_before, "the container's profile was deleted");
    }

    /// The real build never prints `left_out=`. This covers only lines printed before a run (`launch` refuses the word
    /// in every line these tests see, all of them pre-run); a launch's own line is covered by the unit test
    /// `launch::tests::a_launch_sweeps_what_a_killed_one_left`.
    #[test]
    fn the_real_build_has_no_left_out() {
        let turn = turn();
        let forms: [&[&str]; 5] = [
            &[],
            &["--setup"],
            &["--teardown", "--work"],
            &["--mitigations", "a", "b", "c"],
            &["--programs", "p", "--work", "w", "--java-home", "j", "d", "s", "x.exe"],
        ];
        for args in forms {
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            let said = launch(&turn, &args);
            assert_eq!(said.code, 64, "{args:?}: {}", said.line);
        }
    }
}

/// A test build under its cargo name, which is not `lazymkv-menu-launch-no-...`, says so in one line and does nothing
/// else (MR2-R12); the set-up and the removal are refused whatever the name (MR2-E12).
#[cfg(any(
    lazymkv_menu_launch_leaves_out = "container",
    lazymkv_menu_launch_leaves_out = "job",
    lazymkv_menu_launch_leaves_out = "handles",
    lazymkv_menu_launch_leaves_out = "lpac",
    lazymkv_menu_launch_leaves_out = "station",
    lazymkv_menu_launch_leaves_out = "mitigations",
))]
#[test]
fn a_test_build_under_the_real_name_refuses() {
    use std::process::Command;
    const WORDS: [&str; 6] = ["container", "job", "handles", "lpac", "station", "mitigations"];
    let launcher = env!("CARGO_BIN_EXE_lazymkv-menu-launch");
    let work = std::env::temp_dir();
    let work = work.to_str().expect("the temporary folder is not Unicode");
    let run_line = "SBRUN rc=70 cause=setup call=test_build error=0 seconds=0.0 peak_mb=0 left=0 left_out=";
    let forms: [(&[&str], &str); 4] = [
        (&[], run_line),
        (&["--mitigations", "a", "b", "c"], run_line),
        (&["--setup", "--work", work], "SBRUN setup failed call=test_build error=0 left_out="),
        (&["--teardown", "--work", work], "SBRUN teardown failed call=test_build error=0 left_out="),
    ];
    for (args, start) in forms {
        let out = Command::new(launcher).args(args).output().expect("the launcher did not start");
        let text = String::from_utf8(out.stdout).expect("the line is not UTF-8");
        assert!(out.stderr.is_empty(), "{args:?}: standard error was written");
        assert_eq!(out.status.code(), Some(70), "{args:?}: {text:?}");
        assert!(text.ends_with('\n') && text.lines().count() == 1, "{args:?}: not one line: {text:?}");
        let word = text.trim_end().strip_prefix(start).unwrap_or_else(|| panic!("{args:?}: {text:?}"));
        assert!(WORDS.contains(&word), "{args:?}: {text:?}");
    }
}
